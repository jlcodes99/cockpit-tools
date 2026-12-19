//! Numeric overload hints for tracing only. Never feed these into retry policy.
use super::super::upstream_errors;
use axum::http::HeaderMap;
use serde_json::Value;

fn milliseconds(raw: &str) -> Option<u64> {
    let raw = raw.trim();
    if !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse().ok()
}

pub(in super::super) fn http_hint_ms(headers: &HeaderMap) -> Option<u64> {
    headers
        .get_all("retry-after-ms")
        .iter()
        .filter_map(|value| milliseconds(value.to_str().ok()?))
        .max()
}

pub(in super::super) fn event_hint_ms(event: &Value) -> Option<u64> {
    let body = upstream_errors::can_infer_wrapped_error(event, None)
        .then(|| event.get("body"))
        .flatten();
    [
        event.get("headers"),
        event.pointer("/error/headers"),
        event.pointer("/response/error/headers"),
        body.and_then(|body| body.pointer("/error/headers")),
        body.and_then(|body| body.get("headers")),
    ]
    .into_iter()
    .flatten()
    .filter_map(Value::as_object)
    .flatten()
    .filter(|(name, _)| name.eq_ignore_ascii_case("retry-after-ms"))
    .flat_map(|(_, value)| {
        value
            .as_array()
            .map_or_else(|| std::slice::from_ref(value), Vec::as_slice)
    })
    .filter_map(|v| v.as_u64().or_else(|| milliseconds(v.as_str()?)))
    .max()
}

#[cfg(test)]
mod tests {
    use super::super::super::events;
    use super::*;
    use serde_json::json;
    use std::time::Duration;

    #[test]
    fn report_event_status_without_inventing_a_503() {
        for event in [
            json!({"status":502,"code":"server_is_overloaded"}),
            json!({"response":{"error":{"status_code":"502"}}}),
            json!({"status":200,"body":{"error":{"status":502}}}),
        ] {
            assert_eq!(upstream_errors::explicit_error_status(&event), Some(502));
        }
        for event in [
            json!({"code":"server_overloaded"}),
            json!({"status":600}),
            json!({"status":"failed"}),
        ] {
            assert_eq!(upstream_errors::explicit_error_status(&event), None);
        }
    }

    #[test]
    fn event_hint_is_separate_from_retry_timing() {
        let mut event = json!({"type":"error","body":{"error":{"headers":{
            "Retry-After-Ms":["bad",-1,351000,"250",null]
        }}}});
        assert_eq!(event_hint_ms(&event), Some(351000));
        assert_eq!(events::retry_after_event(&event), None);
        event["headers"] = json!({"retry-after":"2"});
        assert_eq!(event_hint_ms(&event), Some(351000));
        assert_eq!(
            events::retry_after_event(&event),
            Some(Duration::from_secs(2))
        );
        event["type"] = json!("response.completed");
        assert_eq!(event_hint_ms(&event), None);
    }

    #[test]
    fn http_hint_only_accepts_unsigned_milliseconds() {
        let mut headers = HeaderMap::new();
        for bad in ["-1", "+1", "1.2", "18446744073709551616", "invalid"] {
            headers.append("retry-after-ms", bad.parse().unwrap());
        }
        assert_eq!(http_hint_ms(&headers), None);
        headers.append("Retry-After-Ms", "351000".parse().unwrap());
        headers.append("Retry-After-Ms", "250".parse().unwrap());
        assert_eq!(http_hint_ms(&headers), Some(351000));
        assert_eq!(events::retry_after_headers(&headers), None);
        headers.insert("retry-after", "2".parse().unwrap());
        assert_eq!(
            events::retry_after_headers(&headers),
            Some(Duration::from_secs(2))
        );
    }
}
