//! Content-free request sizing; large inputs are measured in the parsing worker.
use std::{
    io::Write,
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

// A zero-length top-level tools field is normal for Codex clients declaring
// tools in input. Compare only structural counters, never content or schemas.
#[derive(Default)]
struct ContinuationShape {
    checkpoints: usize,
    instructions: usize,
    tools: usize,
    inline_tools: usize,
    message_audio: usize,
    tool_audio: usize,
}

impl ContinuationShape {
    fn inspect(body: &Value) -> Self {
        let mut shape = Self {
            tools: body["tools"].as_array().map_or(0, Vec::len),
            ..Default::default()
        };
        let audio = |parts: &Value| parts.as_array().map_or(0, |parts| {
            parts.iter().filter(|part| part["type"] == "input_audio").count()
        });
        for item in body["input"].as_array().into_iter().flatten() {
            match item["type"].as_str() {
                Some("compaction" | "compaction_summary" | "context_compaction") => shape.checkpoints += 1,
                Some("additional_tools") => {
                    shape.inline_tools += item["tools"].as_array().map_or(0, Vec::len);
                }
                Some("message") | None => {
                    if matches!(item["role"].as_str(), Some("system" | "developer")) {
                        shape.instructions += 1;
                    }
                    shape.message_audio += audio(&item["content"]);
                }
                Some("function_call_output" | "custom_tool_call_output") => {
                    shape.tool_audio += audio(&item["output"]);
                }
                _ => {}
            }
        }
        shape
    }
}

pub(super) fn trace_continuation(request_id: &str, source: &Value, wire: &Value) {
    if !tracing::enabled!(target: "codex_api", tracing::Level::INFO) {
        return;
    }
    let sent = ContinuationShape::inspect(wire);
    if sent.checkpoints == 0 && sent.message_audio == 0 && sent.tool_audio == 0 {
        return;
    }
    let client = ContinuationShape::inspect(source);
    tracing::info!(target: "codex_api", request_id,
        checkpoints_in=client.checkpoints, checkpoints_out=sent.checkpoints,
        instruction_items_in=client.instructions, instruction_items_out=sent.instructions,
        tools_in=client.tools, tools_out=sent.tools,
        inline_tools_in=client.inline_tools, inline_tools_out=sent.inline_tools,
        message_audio_in=client.message_audio, message_audio_out=sent.message_audio,
        tool_audio_in=client.tool_audio, tool_audio_out=sent.tool_audio,
        "[NativeAPI][continuation_shape]");
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestSize {
    /// Observed alongside the input metrics, before WS history expansion or
    /// HTTP adaptation. Stored on the attempt, not as a byte count.
    #[serde(skip)]
    pub(super) client_reasoning: Option<super::diagnostics::ReasoningSnapshot>,
    #[serde(skip)]
    pub(super) client_sent_top_p: bool,
    /// Decoded client JSON bytes, including whitespace. Field sizes use compact JSON.
    pub total_bytes: u64,
    pub input_bytes: u64,
    pub tools_bytes: u64,
    pub instructions_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_text_characters: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponsesHistoryShape {
    pub input_items: usize,
    pub messages: usize,
    pub tool_calls: usize,
    pub tool_outputs: usize,
    pub compaction_items: usize,
    pub has_previous_response: bool,
    pub has_compaction_control: bool,
}

impl ResponsesHistoryShape {
    pub(super) fn from_body(body: &Value) -> Self {
        let mut shape = Self {
            has_previous_response: body["previous_response_id"].as_str().is_some_and(|id| !id.is_empty()),
            has_compaction_control: body["context_management"].as_array().is_some_and(|controls| {
                controls.iter().any(|control| control["type"] == "compaction")
            }),
            ..Default::default()
        };
        if let Some(items) = body["input"].as_array() {
            shape.input_items = items.len();
            for item in items {
                match item["type"].as_str() {
                    Some("compaction" | "compaction_summary" | "context_compaction") => shape.compaction_items += 1,
                    Some("message" | "agent_message") => shape.messages += 1,
                    Some("function_call_output" | "custom_tool_call_output" | "tool_search_output" | "mcp_approval_response") => shape.tool_outputs += 1,
                    Some("function_call" | "custom_tool_call" | "local_shell_call" | "shell_call" | "computer_call" | "mcp_call" | "tool_search_call" | "web_search_call" | "file_search_call" | "code_interpreter_call" | "image_generation_call") => shape.tool_calls += 1,
                    None if item["role"].is_string() => shape.messages += 1,
                    _ => {}
                }
            }
        } else if body["input"].is_string() {
            shape.input_items = 1;
            shape.messages = 1;
        }
        shape
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponsesHistoryRejection {
    pub client: ResponsesHistoryShape,
    pub upstream: ResponsesHistoryShape,
    pub compaction_request: bool,
    pub rebuilt_history: bool,
    pub recovered_continuation: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverloadRetry {
    pub retry: u32,
    pub wait_ms: u64,
    /// From the first capacity fallback until the first response bytes, or preparation.
    pub recovery_ms: u64,
}

#[derive(Default)]
struct ByteCounter(u64);
impl Write for ByteCounter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len() as u64;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(super) fn json_bytes(value: &Value) -> usize {
    let mut counter = ByteCounter::default();
    // Serializing a Value to an infallible counting writer cannot fail.
    serde_json::to_writer(&mut counter, value).expect("count JSON bytes");
    counter.0 as usize
}

fn text_characters(value: &Value) -> u64 {
    value.as_str().map_or(0, |text| text.chars().count() as u64)
}

fn message_content_characters(value: &Value) -> u64 {
    if let Some(parts) = value.as_array() {
        return parts.iter()
            .filter(|part| matches!(part["type"].as_str(), Some("text" | "input_text" | "output_text")))
            .map(|part| text_characters(&part["text"]))
            .sum();
    }
    text_characters(value)
}

fn message_characters(messages: &[Value]) -> u64 {
    messages.iter()
        .filter(|item| {
            matches!(item["role"].as_str(), Some("user" | "assistant" | "developer" | "system"))
                && matches!(item["type"].as_str(), None | Some("message" | "agent_message"))
        })
        .map(|item| message_content_characters(&item["content"]))
        .sum()
}

fn gemini_text_characters(content: &Value) -> u64 {
    content["parts"].as_array().into_iter().flatten()
        .filter(|part| part["thought"] != true)
        .map(|part| text_characters(&part["text"]))
        .sum()
}

fn input_text_characters(body: &Value, path: &str) -> Option<u64> {
    if !body.is_object() {
        return None;
    }
    if path.ends_with("/responses") || path.ends_with("/responses/compact") {
        let input = &body["input"];
        let input_chars = input.as_array().map_or_else(|| text_characters(input), |items| message_characters(items));
        return Some(input_chars + text_characters(&body["instructions"]));
    }
    if path.ends_with("/chat/completions") || matches!(path, "/v1/messages" | "/api/chat") {
        let chars = body["messages"].as_array().map_or(0, |messages| message_characters(messages));
        return Some(chars + if path == "/v1/messages" { message_content_characters(&body["system"]) } else { 0 });
    }
    if path.ends_with("/completions") {
        let prompt = &body["prompt"];
        return match prompt {
            Value::String(_) => Some(text_characters(prompt)),
            Value::Array(prompts) if prompts.iter().all(Value::is_string) => {
                Some(prompts.iter().map(text_characters).sum())
            }
            _ => None,
        };
    }
    if path.starts_with("/v1beta/models/")
        && (path.ends_with(":generateContent") || path.ends_with(":streamGenerateContent"))
    {
        let chars: u64 = body["contents"].as_array().into_iter().flatten().map(gemini_text_characters).sum();
        let system = body.get("systemInstruction").or_else(|| body.get("system_instruction"));
        return Some(chars + system.map_or(0, gemini_text_characters));
    }
    None
}

pub(super) fn measure(body: &Value, total_bytes: usize, path: &str) -> RequestSize {
    fn field(body: &Value, key: &str) -> u64 {
        body.get(key).map_or(0, |value| json_bytes(value) as u64)
    }
    RequestSize {
        client_reasoning: (path.ends_with("/responses") || path.ends_with("/responses/compact"))
            .then(|| super::diagnostics::ReasoningSnapshot::capture(body)),
        client_sent_top_p: super::diagnostics::client_sent_top_p(body),
        total_bytes: total_bytes as u64,
        input_bytes: field(body, "input"),
        tools_bytes: field(body, "tools"),
        instructions_bytes: field(body, "instructions"),
        input_text_characters: input_text_characters(body, path),
    }
}

#[derive(Default)]
struct Bucket {
    requests: AtomicU64,
    failures: AtomicU64,
    attempts: AtomicU64,
    rejected_attempts: AtomicU64,
}

#[derive(Default)]
pub(super) struct SizeBuckets([Bucket; 4]);

impl SizeBuckets {
    pub(super) fn record(
        &self,
        context: &super::diagnostics::DiagnosticContext,
        success: bool,
        status: u16,
    ) {
        let Some(size) = context
            .attempts
            .first()
            .and_then(|attempt| attempt.request_size.as_ref())
        else {
            return;
        };
        // Client cancellations are not evidence of upstream admission failure.
        if status == 499 {
            return;
        }
        let upstream_bytes = context
            .attempts
            .first()
            .and_then(|attempt| attempt.upstream_request_bytes)
            .unwrap_or(size.total_bytes);
        let (index, label) = match upstream_bytes {
            0..100_000 => (0, "<100KB"),
            100_000..200_000 => (1, "100-200KB"),
            200_000..500_000 => (2, "200-500KB"),
            _ => (3, ">=500KB"),
        };
        let bucket = &self.0[index];
        let requests = bucket.requests.fetch_add(1, Ordering::Relaxed) + 1;
        let failures = bucket
            .failures
            .fetch_add(u64::from(!success), Ordering::Relaxed)
            + u64::from(!success);
        let attempts = bucket
            .attempts
            .fetch_add(context.attempts.len() as u64, Ordering::Relaxed)
            + context.attempts.len() as u64;
        let rejected = context
            .attempts
            .iter()
            .filter(|attempt| !attempt.success)
            .count() as u64;
        let rejected = bucket
            .rejected_attempts
            .fetch_add(rejected, Ordering::Relaxed)
            + rejected;
        tracing::info!(target: "codex_api", request_id=%context.request_id,
            size_bucket=label, request_bytes=size.total_bytes, upstream_request_bytes=upstream_bytes, input_bytes=size.input_bytes,
            tools_bytes=size.tools_bytes, instructions_bytes=size.instructions_bytes,
            attempts=context.attempts.len(), success, bucket_requests=requests,
            bucket_failures=failures, bucket_attempts=attempts, bucket_rejected_attempts=rejected,
            bucket_failure_rate=failures as f64 / requests as f64,
            bucket_mean_attempts=attempts as f64 / requests as f64,
            "[NativeAPI][request_size]");
    }
}
