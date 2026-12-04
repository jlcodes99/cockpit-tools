use super::gemini_desktop_crypto::{fields, Field};
use crate::{
    models::gemini_desktop::{GeminiOverageCredits, GeminiUsageSnapshot, GeminiUsageWindow},
    modules::logger,
};
use http_body_util::BodyExt;
use std::io::Read;

const SERVICE: &str = "assistant.mobile.robin.RobinService";
const ORIGIN: &str = "https://robinfrontend-pa.googleapis.com";
const LIMIT: usize = 1024 * 1024;

fn tier(code: i32) -> Option<String> {
    match code {
        0 => None,
        1 => Some("Free".into()),
        2 => Some("Pro".into()),
        3 => Some("Ultra".into()),
        4 => Some("Plus".into()),
        5 => Some("Neon".into()),
        code if code > 0 => Some(format!("TIER_{code}")),
        _ => None,
    }
}

fn timestamp(field: Field<'_>) -> Result<Option<i64>, String> {
    let Some(bytes) = field.bytes() else {
        return Ok(None);
    };
    let mut seconds = 0;
    for item in fields(bytes) {
        let item = item?;
        if item.number == 1 {
            seconds = item.integer().map(|n| n as i64).unwrap_or(seconds);
        }
    }
    Ok(Some(seconds))
}

fn normalize_pct_used(raw: f32) -> Option<f32> {
    if !raw.is_finite() {
        return None;
    }
    let clamped = (raw as f64).max(0.0);
    // Robin GetUsageInfo returns GxuPool.pct_used as a 0.0..=1.0 ratio (e.g. 0.01 = 1%).
    // Rounding to 4 decimal places avoids f32 noise like 0.01_f32 * 100.0 = 0.9999999776
    // truncating down to 0%.
    let scaled = if clamped <= 1.0 {
        clamped * 100.0
    } else {
        clamped.min(100.0)
    };
    Some(((scaled * 10_000.0).round() / 10_000.0) as f32)
}

fn parse_tooltip(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    let mut title = None;
    let mut sections = Vec::new();
    let mut parsed_any = false;
    for item in fields(bytes) {
        let Ok(item) = item else {
            parsed_any = false;
            break;
        };
        match (item.number, item.wire) {
            (1, 2) => {
                if let Ok(Some(text)) = item.string() {
                    if !text.trim().is_empty() {
                        title = Some(text);
                        parsed_any = true;
                    }
                }
            }
            (2, 2) => {
                let (mut heading, mut description) = (None, None);
                for sub in fields(item.value) {
                    let Ok(sub) = sub else {
                        break;
                    };
                    match (sub.number, sub.wire) {
                        (1, 2) => heading = sub.string().ok().flatten(),
                        (2, 2) => description = sub.string().ok().flatten(),
                        _ => {}
                    }
                }
                match (heading, description) {
                    (Some(h), Some(d)) if !h.trim().is_empty() && !d.trim().is_empty() => {
                        sections.push(format!("{h}: {d}"));
                        parsed_any = true;
                    }
                    (Some(text), _) | (_, Some(text)) if !text.trim().is_empty() => {
                        sections.push(text);
                        parsed_any = true;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if parsed_any {
        let mut parts = Vec::new();
        if let Some(title) = title {
            parts.push(title);
        }
        parts.extend(sections);
        if !parts.is_empty() {
            return Some(parts.join(" · "));
        }
    }
    // Fallback if a server ever returns a plain UTF-8 string.
    std::str::from_utf8(bytes)
        .ok()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn parse_window(pool: u32, bytes: &[u8]) -> Result<GeminiUsageWindow, String> {
    let mut window = GeminiUsageWindow {
        budget_pool_type: pool,
        ..Default::default()
    };
    for field in fields(bytes) {
        let field = field?;
        match (field.number, field.wire) {
            (1, 2) => window.refreshes_at = timestamp(field)?,
            (2, 5) => {
                let value = f32::from_le_bytes(field.value.try_into().unwrap());
                window.pct_used = normalize_pct_used(value);
            }
            (3, 2) => window.title = field.string()?,
            (4, 2) => window.tooltip = parse_tooltip(field.value),
            (5, 0) => window.remaining = field.integer().map(|n| n as i64),
            (6, 0) => window.cap = field.integer().map(|n| n as i64),
            _ => {}
        }
    }
    Ok(window)
}

fn parse_credits(bytes: &[u8]) -> Result<GeminiOverageCredits, String> {
    let mut credits = GeminiOverageCredits::default();
    for field in fields(bytes) {
        let field = field?;
        match (field.number, field.wire) {
            (1, 2) => credits.expires_at = timestamp(field)?,
            (2, 0) => credits.credits_remaining = field.integer().map(|n| n as i64),
            (3, 0) => credits.use_overage_ai_credits = field.integer().map(|n| n != 0),
            (4, 2) => credits.title = field.string()?,
            (5, 2) => credits.description = field.string()?,
            (6, 2) => credits.learn_more_url = field.string()?,
            _ => {}
        }
    }
    Ok(credits)
}

fn parse_setting(bytes: &[u8]) -> Result<Option<bool>, String> {
    let mut enabled = None;
    for field in fields(bytes) {
        let field = field?;
        if let (2, Some(nested)) = (field.number, field.bytes()) {
            for setting in fields(nested) {
                let setting = setting?;
                if setting.number == 1 {
                    enabled = setting.integer().map(|n| n != 0).or(enabled);
                }
            }
        }
    }
    Ok(enabled)
}

fn parse_usage(bytes: &[u8]) -> Result<GeminiUsageSnapshot, String> {
    let mut snapshot = new_snapshot("ok", None);
    for field in fields(bytes) {
        let field = field?;
        match (field.number, field.wire) {
            (2, 0) => snapshot.user_tier_code = field.integer().map(|n| n as i32),
            (3, 2) => {
                let (mut pool, mut window, mut credits) = (None, None, None);
                for item in fields(field.value) {
                    let item = item?;
                    match (item.number, item.wire) {
                        (1, 0) => pool = item.integer(),
                        (2, 2) => window = item.bytes(),
                        (3, 2) => credits = item.bytes(),
                        _ => {}
                    }
                }
                match (pool, window, credits) {
                    (Some(1), Some(bytes), _) => snapshot.five_hour = Some(parse_window(1, bytes)?),
                    (Some(2), Some(bytes), _) => snapshot.weekly = Some(parse_window(2, bytes)?),
                    (Some(3), _, Some(bytes)) => {
                        snapshot.overage_credits = Some(parse_credits(bytes)?)
                    }
                    _ => {}
                }
            }
            (5, 2) => snapshot.smart_model_selection_enabled = parse_setting(field.value)?,
            _ => {}
        }
    }
    snapshot.user_tier = snapshot.user_tier_code.and_then(tier);
    Ok(snapshot)
}

fn parse_user_status(bytes: &[u8]) -> Result<(Option<bool>, Option<i32>), String> {
    let (mut workspace, mut subscription) = (None, None);
    for field in fields(bytes) {
        let field = field?;
        match (field.number, field.wire) {
            (2, 2) => {
                for status in fields(field.value) {
                    let status = status?;
                    if status.number == 1 {
                        workspace = status.integer().map(|n| n != 0).or(workspace);
                    }
                }
            }
            (21, 0) => subscription = field.integer().map(|n| n as i32),
            _ => {}
        }
    }
    Ok((workspace, subscription))
}

fn frame(request: &[u8]) -> Vec<u8> {
    [
        b"\0".as_slice(),
        &(request.len() as u32).to_be_bytes(),
        request,
    ]
    .concat()
}

fn unframe(body: &[u8], gzip: bool) -> Result<Vec<u8>, CallError> {
    let header = body.get(..5).ok_or(CallError::InvalidResponse)?;
    let len = u32::from_be_bytes(header[1..].try_into().unwrap()) as usize;
    if len != body.len() - 5 {
        return Err(CallError::InvalidResponse);
    }
    match header[0] {
        0 => Ok(body[5..].to_vec()),
        1 if gzip => {
            let mut decoded = Vec::new();
            flate2::read::GzDecoder::new(&body[5..])
                .take((LIMIT + 1) as u64)
                .read_to_end(&mut decoded)
                .map_err(|_| CallError::InvalidResponse)?;
            if decoded.len() > LIMIT {
                return Err(CallError::InvalidResponse);
            }
            Ok(decoded)
        }
        _ => Err(CallError::InvalidResponse),
    }
}

#[derive(Debug)]
enum CallError {
    AuthRequired,
    Unimplemented,
    Network,
    Http(u16),
    Grpc(u32),
    InvalidResponse,
}

fn grpc_status(headers: &hyper::HeaderMap) -> Result<Option<u32>, CallError> {
    headers
        .get("grpc-status")
        .map(|value| {
            value
                .to_str()
                .ok()
                .and_then(|text| text.parse().ok())
                .ok_or(CallError::InvalidResponse)
        })
        .transpose()
}

fn check_grpc_status(status: u32) -> Result<(), CallError> {
    match status {
        0 => Ok(()),
        7 | 16 => Err(CallError::AuthRequired),
        12 => Err(CallError::Unimplemented),
        code => Err(CallError::Grpc(code)),
    }
}

async fn call_transport(
    client: &reqwest::Client,
    origin: &str,
    token: &str,
    locale: &str,
    method: &str,
    request: &[u8],
    grpc: bool,
) -> Result<Vec<u8>, CallError> {
    let path = if grpc { "" } else { "/$rpc" };
    let mut outgoing = client
        .post(format!("{origin}{path}/{SERVICE}/{method}"))
        .bearer_auth(token)
        .header("x-ios-bundle-identifier", "com.google.GeminiMacOS");
    if !locale.trim().is_empty() {
        outgoing = outgoing.header("accept-language", locale.trim());
    }
    outgoing = if grpc {
        let framed = frame(request);
        outgoing
            .version(reqwest::Version::HTTP_2)
            .header("content-type", "application/grpc+proto")
            .header("content-length", framed.len().to_string())
            .header("te", "trailers")
            .header("grpc-accept-encoding", "gzip")
            .body(framed)
    } else {
        outgoing
            .header("content-type", "application/x-protobuf")
            .header("content-length", request.len().to_string())
            .body(request.to_vec())
    };
    let response = outgoing.send().await.map_err(|error| {
        logger::log_warn(&format!(
            "[Gemini Desktop] RobinService/{method} (grpc={grpc}) network error: {error}"
        ));
        CallError::Network
    })?;
    match response.status().as_u16() {
        401 | 403 => return Err(CallError::AuthRequired),
        404 | 501 => return Err(CallError::Unimplemented),
        200..=299 => {}
        status => {
            logger::log_warn(&format!(
                "[Gemini Desktop] RobinService/{method} (grpc={grpc}) HTTP {status}"
            ));
            return Err(CallError::Http(status));
        }
    }
    let gzip = response
        .headers()
        .get("grpc-encoding")
        .is_some_and(|value| value == "gzip");
    let mut status = grpc_status(response.headers())?;
    if let Some(code) = status {
        check_grpc_status(code)?;
    }
    let response: hyper::Response<reqwest::Body> = response.into();
    let mut body = response.into_body();
    let mut bytes = Vec::new();
    while let Some(result) = body.frame().await {
        let incoming = result.map_err(|_| CallError::Network)?;
        if let Some(trailers) = incoming.trailers_ref() {
            status = grpc_status(trailers)?.or(status);
        }
        if let Some(data) = incoming.data_ref() {
            if bytes.len() + data.len() > LIMIT {
                return Err(CallError::InvalidResponse);
            }
            bytes.extend_from_slice(data);
        }
    }
    if grpc {
        check_grpc_status(status.ok_or(CallError::InvalidResponse)?)?;
        unframe(&bytes, gzip)
    } else {
        if let Some(status) = status {
            check_grpc_status(status)?;
        }
        Ok(bytes)
    }
}

async fn call(
    client: &reqwest::Client,
    token: &str,
    locale: &str,
    method: &str,
    request: &[u8],
) -> Result<Vec<u8>, CallError> {
    // Gemini macOS client calls `/$rpc/assistant.mobile.robin.RobinService/{method}` with
    // `application/x-protobuf`, which works reliably over HTTP/1.1, HTTP/2, and HTTP/SOCKS proxies.
    match call_transport(client, ORIGIN, token, locale, method, request, false).await {
        Err(CallError::Unimplemented) => {
            call_transport(client, ORIGIN, token, locale, method, request, true).await
        }
        result => result,
    }
}

pub(super) fn new_snapshot(status: &str, error_message: Option<String>) -> GeminiUsageSnapshot {
    GeminiUsageSnapshot {
        schema_version: 1,
        fetched_at: chrono::Utc::now().timestamp(),
        status: status.into(),
        source: "gemini_robin".into(),
        error_message,
        ..Default::default()
    }
}

pub(super) async fn fetch(client: &reqwest::Client, token: &str) -> GeminiUsageSnapshot {
    let config = crate::modules::config::get_user_config();
    let locale = config.language.replace('_', "-");
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        call(client, token, &locale, "GetUsageInfo", &[]),
    )
    .await;
    let payload = match result {
        Ok(Ok(payload)) => payload,
        Ok(Err(CallError::AuthRequired)) => {
            return new_snapshot("auth_required", Some("GEMINI_USAGE_AUTH_REQUIRED".into()))
        }
        Ok(Err(CallError::Unimplemented)) => {
            return new_snapshot("unavailable", Some("GEMINI_USAGE_UNAVAILABLE".into()))
        }
        Ok(Err(CallError::Http(code))) => {
            return new_snapshot("error", Some(format!("GEMINI_USAGE_HTTP_{code}")))
        }
        Ok(Err(CallError::Grpc(code))) => {
            return new_snapshot("error", Some(format!("GEMINI_USAGE_GRPC_{code}")))
        }
        Ok(Err(CallError::InvalidResponse)) => {
            return new_snapshot("error", Some("GEMINI_USAGE_INVALID_RESPONSE".into()))
        }
        Ok(Err(CallError::Network)) | Err(_) => {
            return new_snapshot("error", Some("GEMINI_USAGE_NETWORK".into()))
        }
    };
    let mut snapshot = match parse_usage(&payload) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            logger::log_warn(&format!(
                "[Gemini Desktop] GetUsageInfo response parse error: {error}"
            ));
            return new_snapshot("error", Some("GEMINI_USAGE_INVALID_RESPONSE".into()));
        }
    };
    if let Ok(Ok(status)) = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        call(client, token, &locale, "GetUserStatus", &[]),
    )
    .await
    {
        if let Ok((workspace, subscription)) = parse_user_status(&status) {
            snapshot.is_workspace_user = workspace;
            if snapshot.user_tier_code.is_none() {
                snapshot.user_tier_code = subscription;
                snapshot.user_tier = subscription.and_then(tier);
            }
        }
    }
    snapshot
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::protobuf::{
        encode_len_delim_field, encode_string_field, encode_varint, encode_varint_field,
    };
    use std::io::Write;

    #[test]
    fn usage_presence_ratio_percent_tooltip_message_and_tiers() {
        let tooltip_msg = [
            encode_string_field(1, "How limits work"),
            encode_len_delim_field(
                2,
                &[
                    encode_string_field(1, "Current usage"),
                    encode_string_field(2, "5-hour window."),
                ]
                .concat(),
            ),
        ]
        .concat();
        let five = encode_len_delim_field(
            3,
            &[
                encode_varint_field(1, 1),
                encode_len_delim_field(
                    2,
                    &[
                        encode_len_delim_field(1, &encode_varint_field(1, 43)),
                        [encode_varint(2 << 3 | 5), 0.01_f32.to_le_bytes().to_vec()].concat(),
                        encode_string_field(3, "Current usage"),
                        encode_len_delim_field(4, &tooltip_msg),
                        encode_varint_field(5, 2365),
                        encode_varint_field(6, 2400),
                    ]
                    .concat(),
                ),
            ]
            .concat(),
        );
        let weekly = encode_len_delim_field(
            3,
            &[
                encode_varint_field(1, 2),
                encode_len_delim_field(
                    2,
                    &[
                        [
                            encode_varint(2 << 3 | 5),
                            0.00148119_f32.to_le_bytes().to_vec(),
                        ]
                        .concat(),
                        encode_varint_field(5, 48312),
                        encode_varint_field(6, 48384),
                    ]
                    .concat(),
                ),
            ]
            .concat(),
        );
        let credits = encode_len_delim_field(
            3,
            &[
                encode_varint_field(1, 3),
                encode_len_delim_field(
                    3,
                    &[
                        encode_len_delim_field(1, &encode_varint_field(1, 120)),
                        encode_varint_field(2, 0),
                        encode_varint_field(3, 0),
                        encode_string_field(4, "Credits"),
                        encode_string_field(5, "Description"),
                        encode_string_field(6, "https://example.com"),
                    ]
                    .concat(),
                ),
            ]
            .concat(),
        );
        let snapshot = parse_usage(
            &[
                encode_varint_field(2, 77),
                five,
                weekly,
                credits,
                encode_len_delim_field(5, &encode_len_delim_field(2, &encode_varint_field(1, 0))),
            ]
            .concat(),
        )
        .unwrap();
        assert_eq!(snapshot.user_tier.as_deref(), Some("TIER_77"));
        let window = snapshot.five_hour.unwrap();
        assert_eq!(window.pct_used, Some(1.0));
        assert_eq!(window.refreshes_at, Some(43));
        assert_eq!(window.remaining, Some(2365));
        assert_eq!(window.cap, Some(2400));
        assert_eq!(
            window.tooltip.as_deref(),
            Some("How limits work · Current usage: 5-hour window.")
        );
        let weekly_window = snapshot.weekly.unwrap();
        assert!(weekly_window.pct_used.unwrap() > 0.14 && weekly_window.pct_used.unwrap() < 0.15);
        let credits = snapshot.overage_credits.unwrap();
        assert_eq!(
            (
                credits.expires_at,
                credits.credits_remaining,
                credits.use_overage_ai_credits
            ),
            (Some(120), Some(0), Some(false))
        );
        assert_eq!(snapshot.smart_model_selection_enabled, Some(false));
        let empty = parse_usage(&encode_varint_field(2, 0)).unwrap();
        assert_eq!(empty.user_tier, None);
        assert!(
            empty.five_hour.is_none() && empty.weekly.is_none() && empty.overage_credits.is_none()
        );
        assert_eq!(
            (1..=5).filter_map(tier).collect::<Vec<_>>(),
            ["Free", "Pro", "Ultra", "Plus", "Neon"]
        );
    }

    #[test]
    fn workspace_parser_never_invents_missing_values() {
        assert_eq!(parse_user_status(&[]).unwrap(), (None, None));
        assert_eq!(
            parse_user_status(
                &[
                    encode_len_delim_field(2, &encode_varint_field(1, 0)),
                    encode_varint_field(21, 4),
                ]
                .concat()
            )
            .unwrap(),
            (Some(false), Some(4))
        );
    }

    #[test]
    fn validates_identity_and_gzip_grpc_frames() {
        let original = b"protobuf";
        assert_eq!(unframe(&frame(original), false).unwrap(), original);
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(original).unwrap();
        let mut gz = frame(&encoder.finish().unwrap());
        gz[0] = 1;
        assert!(unframe(&gz, false).is_err());
        assert_eq!(unframe(&gz, true).unwrap(), original);
        gz.pop();
        assert!(unframe(&gz, true).is_err());
    }

    #[tokio::test]
    async fn native_grpc_reads_status_from_http2_trailers() {
        use http_body_util::StreamBody;
        use hyper::{
            body::{Bytes, Frame, Incoming},
            server::conn::http2,
            service::service_fn,
            Request, Response,
        };
        use hyper_util::rt::{TokioExecutor, TokioIo};
        use std::convert::Infallible;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            http2::Builder::new(TokioExecutor::new())
                .serve_connection(
                    TokioIo::new(stream),
                    service_fn(|request: Request<Incoming>| async move {
                        assert_eq!(request.uri().path(), format!("/{SERVICE}/GetUsageInfo"));
                        assert_eq!(request.headers()["te"], "trailers");
                        assert_eq!(
                            request.headers()["x-ios-bundle-identifier"],
                            "com.google.GeminiMacOS"
                        );
                        let body = request.into_body().collect().await.unwrap().to_bytes();
                        assert_eq!(unframe(&body, false).unwrap(), b"fixture request");
                        let mut trailers = hyper::HeaderMap::new();
                        trailers.insert("grpc-status", "12".parse().unwrap());
                        trailers.insert("grpc-message", "Unimplemented".parse().unwrap());
                        let body = StreamBody::new(futures_util::stream::iter([
                            Ok::<_, Infallible>(Frame::data(Bytes::from(frame(
                                b"ignored payload",
                            )))),
                            Ok(Frame::trailers(trailers)),
                        ]));
                        Ok::<_, Infallible>(
                            Response::builder()
                                .header("content-type", "application/grpc+proto")
                                .body(body)
                                .unwrap(),
                        )
                    }),
                )
                .await
                .unwrap();
        });
        let client = reqwest::Client::builder()
            .http2_prior_knowledge()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(3))
            .build()
            .unwrap();
        let result = call_transport(
            &client,
            &origin,
            "fixture token",
            "zh-CN",
            "GetUsageInfo",
            b"fixture request",
            true,
        )
        .await;
        assert!(matches!(result, Err(CallError::Unimplemented)));
        server.abort();
    }

    #[tokio::test]
    async fn rpc_transport_sets_explicit_zero_content_length_for_empty_body() {
        use http_body_util::Full;
        use hyper::{
            body::{Bytes, Incoming},
            server::conn::http1,
            service::service_fn,
            Request, Response,
        };
        use hyper_util::rt::TokioIo;
        use std::convert::Infallible;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            http1::Builder::new()
                .serve_connection(
                    TokioIo::new(stream),
                    service_fn(|request: Request<Incoming>| async move {
                        assert_eq!(
                            request.uri().path(),
                            format!("/$rpc/{SERVICE}/GetUsageInfo")
                        );
                        assert_eq!(request.headers()["content-length"], "0");
                        assert_eq!(request.headers()["content-type"], "application/x-protobuf");
                        assert_eq!(request.headers()["accept-language"], "zh-CN");
                        Ok::<_, Infallible>(
                            Response::builder()
                                .header("content-type", "application/x-protobuf")
                                .body(Full::new(Bytes::from(encode_varint_field(2, 2))))
                                .unwrap(),
                        )
                    }),
                )
                .await
                .unwrap();
        });
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(3))
            .build()
            .unwrap();
        let bytes = call_transport(
            &client,
            &origin,
            "fixture token",
            "zh-CN",
            "GetUsageInfo",
            &[],
            false,
        )
        .await
        .unwrap();
        let snapshot = parse_usage(&bytes).unwrap();
        assert_eq!(snapshot.user_tier.as_deref(), Some("Pro"));
        server.abort();
    }
}
