//! Derive backend routing hints after all body/model/tier mutations (CPA v8).
use super::ServiceError;
use axum::http::{HeaderMap, HeaderValue};
use serde_json::Value;

pub(in crate::modules::codex_native_api) const ROUTING_HINT: &str = "x-codex-routing-hint";

pub(crate) fn finalize_routing_hint(
    headers: &mut HeaderMap,
    body: &Value,
    chatgpt_backend: bool,
    explicit_headers: &HeaderMap,
) -> Result<(), ServiceError> {
    if !chatgpt_backend {
        return Ok(());
    }
    headers.remove(ROUTING_HINT);
    // Selected account/model header overrides are operator-owned. A forwarded
    // client hint is not: it may still name the pre-mapping parent model/tier.
    if let Some(value) = explicit_headers
        .get(ROUTING_HINT)
        .filter(|value| value.to_str().is_ok_and(|value| !value.trim().is_empty()))
    {
        headers.insert(ROUTING_HINT, value.clone());
        return Ok(());
    }
    let Some(model) = body
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Ok(());
    };
    let mut hint = format!("model={model}");
    if let Some(tier) = body
        .get("service_tier")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|tier| !tier.is_empty())
    {
        hint.push_str(";tier=");
        hint.push_str(tier);
    }
    let value = HeaderValue::from_str(&hint).map_err(|_| {
        ServiceError::new(
            400,
            "invalid_protocol_identity",
            "Model or service tier cannot form a routing header",
        )
    })?;
    headers.insert(ROUTING_HINT, value);
    Ok(())
}
