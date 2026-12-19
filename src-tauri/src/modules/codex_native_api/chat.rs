//! Chat/Completions compatibility at the edge of the native Responses engine.
//! Protocol definitions: OpenAI's Chat streaming reference and Responses migration guide.
use serde_json::Value;

use super::contract::ServiceError;

#[path = "chat_output.rs"]
mod output;
#[path = "chat_request.rs"]
mod request;
#[path = "chat_stream.rs"]
mod stream;
#[path = "chat_tools.rs"]
mod tools;

pub use output::response_to_chat;
pub(crate) use output::{chat_usage, finish_reason, image_mime};
pub use request::prepare_request;
pub(super) use request::prepare_responses_ingress;
pub use stream::ChatStreamAdapter;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatFlavor {
    ChatCompletions,
    Completions,
}

#[derive(Clone, Debug)]
pub struct ChatContext {
    pub flavor: ChatFlavor,
    pub model: String,
    pub include_usage: bool,
    pub legacy_functions: bool,
    /// Request-local alias -> client name, also used by streaming tool deltas.
    pub tool_names: std::collections::BTreeMap<String, String>,
}

impl ChatContext {
    pub(crate) fn tool_name<'a>(&'a self, name: &'a str) -> &'a str {
        self.tool_names
            .get(name)
            .map(String::as_str)
            .unwrap_or(name)
    }
}

pub struct ChatRequest {
    pub responses: Value,
    pub context: ChatContext,
    pub stream: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StreamOutput {
    Event(Value),
    Done,
}

pub(crate) fn invalid(field: &str, reason: &str) -> ServiceError {
    ServiceError::new(400, "invalid_chat_parameter", format!("{field}: {reason}"))
}

pub(crate) fn incompatible(field: &str, reason: &str) -> ServiceError {
    ServiceError::new(
        400,
        "chat_parameter_not_representable",
        format!("{field}: {reason}"),
    )
}

pub(crate) fn upstream_error(reason: impl Into<String>) -> ServiceError {
    ServiceError::new(502, "invalid_chat_upstream_response", reason)
}

#[cfg(test)]
mod phase_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn progress_and_two_answers_match_stream_and_json_with_unicode_citations() {
        let context = ChatContext {
            flavor: ChatFlavor::ChatCompletions,
            model: "test".into(),
            include_usage: false,
            legacy_functions: false,
            tool_names: Default::default(),
        };
        let mut adapter = ChatStreamAdapter::new(context.clone());
        let mut output = Vec::new();
        let mut events = Vec::new();
        for (id, phase, text) in [
            ("p", "commentary", "checking"),
            ("a", "final_answer", "好"),
            ("b", "final_answer", "yes"),
        ] {
            let mut item = json!({"type":"message","id":id,"phase":phase,"content":[]});
            events.push(json!({"type":"response.output_item.added","item":item}));
            events.push(json!({"type":"response.output_text.delta","item_id":id,"delta":text}));
            item["content"] = json!([{"type":"output_text","text":text}]);
            if id == "b" {
                item["content"][0]["annotations"] = json!([{"type":"url_citation","url":"https://example.org","start_index":0,"end_index":3}]);
            }
            events.push(json!({"type":"response.output_item.done","item":item}));
            output.push(item);
        }
        let response = json!({"id":"resp_x","status":"completed","output":output});
        let result = response_to_chat(&response, &context).unwrap();
        let message = &result["choices"][0]["message"];
        assert_eq!(message["content"], "好\n\nyes");
        assert_eq!(message["reasoning_content"], "checking");
        assert_eq!(message["annotations"][0]["url_citation"]["start_index"], 3);
        events.push(json!({"type":"response.completed","response":response}));
        let mut text = String::new();
        let mut progress = String::new();
        let mut citations = Vec::new();
        for event in events {
            for chunk in adapter.push(&event).unwrap() {
                if let StreamOutput::Event(c) = chunk {
                    let d = &c["choices"][0]["delta"];
                    text.push_str(d["content"].as_str().unwrap_or_default());
                    progress.push_str(d["reasoning_content"].as_str().unwrap_or_default());
                    if let Some(a) = d["annotations"].as_array() {
                        citations.extend(a.clone());
                    }
                }
            }
        }
        assert_eq!(message["content"], text);
        assert_eq!(message["reasoning_content"], progress);
        assert_eq!(message["annotations"], Value::Array(citations));
    }
}
