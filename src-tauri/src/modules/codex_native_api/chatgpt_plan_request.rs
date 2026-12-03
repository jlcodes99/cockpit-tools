//! Request-only SIWC compatibility. Never rewrite the replay/history source.
use axum::http::{header, HeaderMap, HeaderValue};
use serde_json::{json, Value};

use super::contract::ServiceError;

fn unsupported_configuration(index: usize) -> ServiceError {
    let param = format!("input[{index}]");
    let message = "ChatGPT plan configuration updates can only change reasoning effort";
    ServiceError::new(400, "subscription_sharing_unsupported_capability", message)
        .with_error_details(json!({
            "code":"subscription_sharing_unsupported_capability",
            "message":message,
            "param":param,
        }))
}

/// A configuration update must not silently discard a tool declaration,
/// tool_choice restriction, or an unknown future setting. The public Responses
/// update contract currently changes only reasoning effort.
pub(super) fn validate_configuration_updates(body: &Value) -> Result<(), ServiceError> {
    let Some(input) = body.get("input").and_then(Value::as_array) else {
        return Ok(());
    };
    for (index, item) in input.iter().enumerate() {
        if item["type"] != "configuration_update" {
            continue;
        }
        let object = item.as_object().expect("typed update is an object");
        if object
            .keys()
            .any(|key| !matches!(key.as_str(), "type" | "id" | "reasoning"))
        {
            return Err(unsupported_configuration(index));
        }
        if let Some(reasoning) = object.get("reasoning").filter(|value| !value.is_null()) {
            if reasoning
                .as_object()
                .is_none_or(|value| value.keys().any(|key| key != "effort"))
                || reasoning
                    .get("effort")
                    .is_some_and(|effort| !effort.is_null() && !effort.is_string())
            {
                return Err(unsupported_configuration(index));
            }
        }
    }
    Ok(())
}

pub(super) fn latest_configuration_effort(body: &Value) -> Option<&str> {
    body.get("input")?.as_array()?.iter().rev().find_map(|item| {
        if item["type"] != "configuration_update" {
            return None;
        }
        item.pointer("/reasoning/effort")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|effort| !effort.is_empty())
    })
}

/// SIWC currently rejects configuration_update input items. Collapse their
/// last usable effort into the request-level setting, accepting prompt-cache
/// prefix changes. An already resolved explicit model suffix takes precedence.
/// Validate every item before mutation so a rejected request stays unchanged.
pub(super) fn collapse_configuration_updates(
    body: &mut Value,
    keep_top_level_effort: bool,
) -> Result<(), ServiceError> {
    validate_configuration_updates(body)?;
    let Some(input) = body.get("input").and_then(Value::as_array) else {
        return Ok(());
    };
    if !input.iter().any(|item| item["type"] == "configuration_update") {
        return Ok(());
    }
    let effort = latest_configuration_effort(body).map(str::to_ascii_lowercase);
    if !keep_top_level_effort
        && effort.is_some()
        && body
            .get("reasoning")
            .is_some_and(|value| !value.is_null() && !value.is_object())
    {
        return Err(
            ServiceError::new(400, "invalid_request_error", "reasoning must be an object")
                .with_error_details(json!({
                    "code":"invalid_request_error",
                    "message":"reasoning must be an object",
                    "param":"reasoning",
                })),
        );
    }
    body["input"]
        .as_array_mut()
        .expect("array checked above")
        .retain(|item| item["type"] != "configuration_update");
    if !keep_top_level_effort {
        if let Some(effort) = effort {
            if body.get("reasoning").is_none_or(Value::is_null) {
                body["reasoning"] = json!({});
            }
            body["reasoning"]["effort"] = Value::String(effort);
        }
    }
    Ok(())
}

/// Public SIWC requests identify this application and must not inherit Codex
/// backend feature/routing headers from the downstream client. Correlation IDs
/// have already passed through the caller/account identity boundary; retain them.
pub(super) fn prepare_headers(headers: &mut HeaderMap) {
    let internal: Vec<_> = headers
        .keys()
        .filter(|name| {
            matches!(
                name.as_str(),
                "originator" | "openai-beta" | "chatgpt-account-id"
            ) || name.as_str().starts_with("x-codex-")
                || name.as_str().starts_with("x-openai-internal-")
        })
        .cloned()
        .collect();
    for name in internal {
        headers.remove(name);
    }
    headers.insert(
        header::USER_AGENT,
        HeaderValue::from_static(concat!("CockpitTools/", env!("CARGO_PKG_VERSION"))),
    );
}
