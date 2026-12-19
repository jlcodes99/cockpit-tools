//! Distinguish an explicitly reasoning-only terminal from a partial terminal,
//! a no-generation prewarm, or an answer delivered in earlier stream frames.
use super::events::{completed_response, response_terminal_kind, ResponseObservation};
use serde_json::{json, Value};

fn nonblank(value: &Value) -> bool {
    value.as_str().is_some_and(|s| !s.trim().is_empty())
}

fn product(item: &Value) -> bool {
    match item["type"].as_str() {
        Some("reasoning") => false,
        Some("message") => {
            nonblank(&item["text"])
                || nonblank(&item["content"])
                || item["content"].as_array().is_some_and(|parts| {
                    parts.iter().any(|part| match part["type"].as_str() {
                        Some("text" | "output_text") => nonblank(&part["text"]),
                        Some("refusal") => nonblank(&part["refusal"]),
                        _ => true,
                    })
                })
        }
        _ => true,
    }
}

pub(super) fn empty_completion(event: &Value) -> bool {
    let response = event.get("response").unwrap_or(event);
    matches!(
        response_terminal_kind(event),
        Some("response.completed" | "response.done")
    ) && completed_response(event)
        && response["generate"] != false
        && !nonblank(&response["output_text"])
        && response["output"]
            .as_array()
            .is_some_and(|items| !items.is_empty() && !items.iter().any(product))
}

pub(super) const CODE: &str = "empty_response_output";
pub(super) const MESSAGE: &str = "Upstream completed without a visible answer or tool call";

impl ResponseObservation {
    // Run after the pre-output retry decision. Reasoning may have incurred
    // usage, so never turn this failure into an automatic replay.
    pub(super) fn check_product(&mut self, event: &mut Value, request: &Value) -> bool {
        if self.visible_product || request["generate"] == false {
            return false;
        }
        self.visible_product = match event["type"].as_str() {
            Some("response.output_text.delta" | "response.refusal.delta") => {
                nonblank(&event["delta"])
            }
            Some("response.output_text.done" | "response.refusal.done") => {
                nonblank(&event["text"]) || nonblank(&event["refusal"])
            }
            Some("response.output_item.added" | "response.output_item.done") => {
                product(&event["item"])
            }
            Some("response.content_part.added" | "response.content_part.done") => {
                nonblank(&event["part"]["text"]) || nonblank(&event["part"]["refusal"])
            }
            Some("response.image_generation_call.partial_image") => {
                nonblank(&event["partial_image_b64"])
            }
            Some(
                "response.function_call_arguments.delta" | "response.custom_tool_call_input.delta",
            ) => true,
            Some("response.completed" | "response.done") if empty_completion(event) => {
                event["type"] = json!("response.failed");
                let response = if event["response"].is_object() {
                    &mut event["response"]
                } else {
                    event
                };
                response["status"] = json!("failed");
                response["error"] = json!({"code":CODE,"message":MESSAGE,"status":502});
                return true;
            }
            _ => false,
        };
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(items: Value) -> Value {
        json!({"type":"response.completed","response":{"status":"completed","id":"resp_1",
            "error":null,"usage":{"output_tokens":14},"output":items}})
    }

    #[test]
    fn reasoning_only_reports_failure_with_actual_usage() {
        let mut event = end(json!([{"type":"reasoning","summary":[{"text":"summary"}]},
            {"type":"message","content":[{"type":"output_text","text":" "}]}]));
        let mut observed = ResponseObservation::default();
        assert!(observed.check_product(&mut event, &json!({})));
        observed.observe(&event);
        assert!(observed.terminal && !observed.succeeded);
        assert_eq!(observed.usage.unwrap()["output_tokens"], 14);
        assert_eq!(observed.http_status, Some(502));
        assert_eq!(event["response"]["error"]["code"], CODE);
    }

    #[test]
    fn preserves_visible_deltas_prewarm_partial_and_non_text_results() {
        let mut observation = ResponseObservation::default();
        let mut event = end(json!([{"type":"reasoning"}]));
        assert!(!observation.check_product(&mut event, &json!({"generate":false})));
        observation.check_product(
            &mut json!({"type":"response.output_text.delta","delta":"ok"}),
            &Value::Null,
        );
        assert!(!observation.check_product(&mut event, &Value::Null));
        assert!(!empty_completion(&end(json!([]))));
        for item in [
            json!({"type":"function_call"}),
            json!({"type":"image_generation_call"}),
            json!({"type":"message","content":[{"type":"refusal","refusal":"no"}]}),
            json!({"type":"future_output"}),
        ] {
            assert!(!empty_completion(&end(json!([{"type":"reasoning"},item]))));
        }
    }
}
