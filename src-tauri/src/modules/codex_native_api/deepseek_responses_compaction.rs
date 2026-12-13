//! Fit Codex's summary request to the documented DeepSeek Responses body limit.
use std::collections::HashSet;

#[cfg(test)]
use axum::http::HeaderMap;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::modules::{config, i18n};

use super::super::{
    contract::ServiceError, identity, request_metrics::json_bytes, upstream_errors,
};

// https://api-docs.deepseek.com/guides/vision/#limits
pub(in crate::modules::codex_native_api) const LIMIT: usize = 48 * 1024 * 1024;
const EXCERPT_BYTES: usize = 8 * 1024;
const INLINE_IMAGE_OMITTED: &str =
    "[An earlier inline image was omitted from this summary request.]";
const EXCERPT_OMISSION: &str =
    "\n[Middle of earlier content omitted for the conversation summary.]\n";

pub(in crate::modules::codex_native_api) use identity::is_summary_request;

fn is_user(item: &Value) -> bool {
    item["role"] == "user" && item["type"].as_str().is_none_or(|kind| kind == "message")
}

fn tool_output(item: &mut Value) -> Option<&mut Value> {
    matches!(
        item["type"].as_str(),
        Some("function_call_output" | "custom_tool_call_output")
    )
    .then(|| item.get_mut("output"))
    .flatten()
}

fn parts(item: &mut Value) -> Option<&mut Vec<Value>> {
    if matches!(item["role"].as_str(), Some("user" | "assistant")) {
        return item.get_mut("content").and_then(Value::as_array_mut);
    }
    tool_output(item).and_then(Value::as_array_mut)
}

fn inline_image(part: &Value) -> Option<&str> {
    let url = part["image_url"].as_str()?;
    (part["type"] == "input_image" && url.starts_with("data:image/")).then_some(url)
}

fn omit_image(part: &mut Value, bytes: &mut usize) {
    let replacement = json!({"type": "input_text", "text": INLINE_IMAGE_OMITTED});
    let old = json_bytes(part);
    let new = json_bytes(&replacement);
    if old > new {
        *bytes -= old - new;
        *part = replacement;
    }
}

fn excerpt(value: &mut Value, bytes: &mut usize) {
    let Some(text) = value.as_str().filter(|text| text.len() > EXCERPT_BYTES) else {
        return;
    };
    let mut head = EXCERPT_BYTES / 2;
    let mut tail = text.len() - EXCERPT_BYTES / 2;
    while !text.is_char_boundary(head) {
        head -= 1;
    }
    while !text.is_char_boundary(tail) {
        tail += 1;
    }
    let replacement = Value::String(format!(
        "{}{}{}",
        &text[..head],
        EXCERPT_OMISSION,
        &text[tail..]
    ));
    let old = json_bytes(value);
    let new = json_bytes(&replacement);
    if old > new {
        *bytes -= old - new;
        *value = replacement;
    }
}

fn shrink_history(body: &mut Value, bytes: &mut usize, limit: usize) {
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    let mut user_messages = input
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, item)| is_user(item));
    // The last user message is the summary instruction. Preserve it and the
    // latest real user message, including any images attached to that message.
    let Some((summary, _)) = user_messages.next() else {
        return;
    };
    let recent = user_messages.next().map_or(summary, |(index, _)| index);

    let mut seen = HashSet::<[u8; 32]>::new();
    for (index, item) in input.iter_mut().enumerate().rev() {
        for part in parts(item).into_iter().flatten().rev() {
            if let Some(image) = inline_image(part) {
                if !seen.insert(Sha256::digest(image.as_bytes()).into()) && index < recent {
                    omit_image(part, bytes);
                    if *bytes <= limit {
                        return;
                    }
                }
            }
        }
    }

    for item in &mut input[..summary] {
        let Some(output) = tool_output(item) else {
            continue;
        };
        if let Some(parts) = output.as_array_mut() {
            for part in parts {
                if part["type"] == "input_text" {
                    if let Some(text) = part.get_mut("text") {
                        excerpt(text, bytes);
                    }
                    if *bytes <= limit {
                        return;
                    }
                }
            }
        } else {
            excerpt(output, bytes);
            if *bytes <= limit {
                return;
            }
        }
    }

    for item in &mut input[..recent] {
        if let Some(parts) = parts(item) {
            for part in parts {
                if inline_image(part).is_some() {
                    omit_image(part, bytes);
                } else if matches!(part["type"].as_str(), Some("input_text" | "output_text")) {
                    if let Some(text) = part.get_mut("text") {
                        excerpt(text, bytes);
                    }
                }
                if *bytes <= limit {
                    return;
                }
            }
        } else if matches!(item["role"].as_str(), Some("user" | "assistant")) {
            if let Some(text) = item.get_mut("content") {
                excerpt(text, bytes);
            }
            if *bytes <= limit {
                return;
            }
        }
    }
}

pub(in crate::modules::codex_native_api) fn too_large(
    bytes: usize,
    upstream_not_sent: bool,
) -> ServiceError {
    let message = i18n::translate(
        &config::get_user_config().language,
        "common.networkErrors.deepseekCompactionTooLarge",
        &[],
    );
    ServiceError::new(413, upstream_errors::REQUEST_SCOPED, message)
        .with_error_details(
            json!({"code": "request_too_large", "request_bytes": bytes, "limit_bytes": LIMIT}),
        )
        .with_upstream_not_sent(upstream_not_sent)
}

pub(in crate::modules::codex_native_api) fn fit(
    mut body: Value,
) -> Result<(Value, Vec<u8>), ServiceError> {
    let mut bytes = json_bytes(&body);
    if bytes > LIMIT {
        shrink_history(&mut body, &mut bytes, LIMIT);
    }
    if bytes > LIMIT {
        return Err(too_large(bytes, true));
    }
    let encoded = serde_json::to_vec(&body)
        .map_err(|error| ServiceError::new(502, "upstream_request_invalid", error.to_string()))?;
    if encoded.len() > LIMIT {
        return Err(too_large(encoded.len(), true));
    }
    Ok((body, encoded))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deepseek_compaction_recognizes_codex_metadata_and_legacy_prompt() {
        // Codex's unmodified default summary instruction, sent by older clients.
        let prompt = "You are performing a CONTEXT CHECKPOINT COMPACTION. Create a handoff summary for another LLM that will resume the task.\n\nInclude:\n- Current progress and key decisions made\n- Important context, constraints, or user preferences\n- What remains to be done (clear next steps)\n- Any critical data, examples, or references needed to continue\n\nBe concise, structured, and focused on helping the next LLM seamlessly continue the work.\n";
        let legacy = json!({"input": [{"type":"message","role":"user",
            "content":[{"type":"input_text","text":prompt}]}]});
        assert!(is_summary_request(&HeaderMap::new(), &legacy).unwrap());
        let legacy_windows =
            json!({"input": [{"role":"user","content":prompt.replace('\n', "\r\n")}]});
        assert!(is_summary_request(&HeaderMap::new(), &legacy_windows).unwrap());

        let mut headers = HeaderMap::new();
        headers.insert(
            "x-codex-turn-metadata",
            r#"{"request_kind":"turn"}"#.parse().unwrap(),
        );
        assert!(!is_summary_request(&headers, &legacy).unwrap());

        let body = json!({"input":[{"role":"user","content":"Summarize this conversation."}]});
        assert!(!is_summary_request(&HeaderMap::new(), &body).unwrap());
        headers.insert(
            "x-codex-turn-metadata",
            r#"{"request_kind":"compaction"}"#.parse().unwrap(),
        );
        assert!(is_summary_request(&headers, &body).unwrap());
    }

    #[test]
    fn deepseek_compaction_preserves_the_latest_image_and_instructions() {
        let url = format!("data:image/png;base64,{}", "A".repeat(2000));
        let image = json!({"type":"input_image","image_url":url});
        let mut body = json!({"instructions":"Keep all instructions","input":[
            {"role":"user","content":[image.clone()]},
            {"role":"user","content":[image.clone(),{"type":"input_text","text":"Current question"}]},
            {"role":"user","content":"Summary instruction"}
        ]});
        let original = body.clone();
        let mut bytes = json_bytes(&body);
        let limit = bytes - 1000;
        shrink_history(&mut body, &mut bytes, limit);
        assert_eq!(bytes, json_bytes(&body));
        assert!(bytes <= limit);
        assert_eq!(body["input"][0]["content"][0]["text"], INLINE_IMAGE_OMITTED);
        assert_eq!(body["input"][1], original["input"][1]);
        assert_eq!(body["input"][2], original["input"][2]);
        assert_eq!(body["instructions"], original["instructions"]);
    }

    #[test]
    fn deepseek_compaction_leaves_a_request_that_already_fits_unchanged() {
        let body = json!({"instructions":"Keep this instruction","input":[
            {"role":"user","content":"Earlier question"},
            {"role":"user","content":"Summary instruction"}
        ]});
        let (fitted, encoded) = fit(body.clone()).unwrap();
        assert_eq!(fitted, body);
        assert_eq!(encoded, serde_json::to_vec(&body).unwrap());
    }
}
