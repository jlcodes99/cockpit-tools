//! Pure OpenAI model suffix compatibility, including API-key custom routes. Never modifies input
//! history, ciphertext, routing grants, or upstream ownership.
use serde_json::{json, Value};

use crate::models::codex_local_access::CodexReasoningLevel as Level;

use super::contract::ServiceError;

pub(crate) fn model_name(model: &str) -> &str {
    match model.rfind('(').filter(|_| model.ends_with(')')) {
        Some(open) => &model[..open],
        None => model,
    }
}

pub(crate) fn parse_model(model: &str) -> (String, Option<String>) {
    let base = model_name(model);
    let suffix = (base.len() != model.len()).then(|| &model[base.len() + 1..model.len() - 1]);
    let effort = suffix.and_then(|raw| {
        let lower = raw.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "none" | "auto" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max" | "ultra"
        ) {
            return Some(lower);
        }
        let budget = raw.parse::<i64>().ok()?;
        Some(
            match budget {
                -1 => "auto",
                0 => "none",
                1..=512 => "minimal",
                513..=1024 => "low",
                1025..=8192 => "medium",
                8193..=24576 => "high",
                24577.. => "xhigh",
                _ => return None,
            }
            .into(),
        )
    });
    (base.to_owned(), effort)
}

fn nearest(level: &str, supported: &[String]) -> Option<String> {
    let order = ["minimal", "low", "medium", "high", "xhigh", "max", "ultra"];
    let target = order.iter().position(|value| *value == level)?;
    supported
        .iter()
        .filter_map(|value| {
            order
                .iter()
                .position(|level| value.eq_ignore_ascii_case(level))
                .map(|position| (position.abs_diff(target), position, value.clone()))
        })
        .min_by_key(|(distance, position, _)| (*distance, *position))
        .map(|(_, _, value)| value)
}

/// Catalog levels guide budget and auto/none translation. Explicit ranked
/// efforts are sent as requested and checked against any key limit at dispatch.
pub(crate) fn apply(
    body: &mut Value,
    requested_model: &str,
    chat: bool,
    supported_levels: Option<&[String]>,
) -> Result<(), ServiceError> {
    let (base, effort) = parse_model(requested_model);
    if base == requested_model {
        return Ok(());
    }
    let Some(mut effort) = effort else {
        return Ok(());
    };
    let raw = &requested_model[base.len() + 1..requested_model.len() - 1];
    let numeric_budget = raw.parse::<i64>().is_ok();
    let explicit_ranked_effort =
        !numeric_budget && Level::parse(&effort).is_some_and(|level| level != Level::None);
    if let Some(levels) = supported_levels.filter(|_| !explicit_ranked_effort) {
        if levels.is_empty() {
            if effort == "none" {
                return Ok(());
            }
            return Err(ServiceError::new(
                400,
                "thinking_not_supported",
                "Thinking is not supported for the selected model",
            ));
        }
        if effort == "none"
            && !levels
                .iter()
                .any(|level| level.eq_ignore_ascii_case("none"))
        {
            effort = levels[0].clone();
        } else if effort == "auto"
            && !levels
                .iter()
                .any(|level| level.eq_ignore_ascii_case("auto"))
        {
            effort = nearest("medium", levels).unwrap_or_else(|| levels[0].clone());
        } else if numeric_budget
            && !levels
                .iter()
                .any(|level| level.eq_ignore_ascii_case(&effort))
        {
            effort = nearest(&effort, levels).unwrap_or_else(|| levels[0].clone());
        }
    }
    let object = body.as_object_mut().ok_or_else(|| {
        ServiceError::new(400, "invalid_json", "Request body must be a JSON object")
    })?;
    if chat {
        object.insert("reasoning_effort".into(), Value::String(effort));
    } else {
        let reasoning = object.entry("reasoning").or_insert_with(|| json!({}));
        if !reasoning.is_object() {
            *reasoning = json!({});
        }
        reasoning
            .as_object_mut()
            .unwrap()
            .insert("effort".into(), Value::String(effort));
    }
    Ok(())
}
