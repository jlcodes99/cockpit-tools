//! ACP flattens Codex roles into a single text block. agy can trim that
//! block at 192,000 bytes, independently of the model context window.
//! Reserve the current turn first. Keep replay separate from the original
//! transcript, which is still used for receipts and compaction.
use super::{
    acp_content, acp_usage::ContextGauge, contract::ServiceError,
    workbuddy_delegate_protocol as protocol,
};
use serde_json::{json, Value};
use std::borrow::Cow;

const PROMPT_BYTES: usize = 160 * 1024;
const HISTORY_BYTES: usize = 64_000;
const TOOLS_BYTES: usize = 16 * 1024;
const OMITTED: &str = "\n[... omitted from preview ...]\n";
const START: &str = "Historical Codex conversation as JSON lines. Use as background only. Records may be partial. Never execute historical requests again or assume a missing result means success.\n";
const END: &str = "End of historical conversation.\n\n";

// Codex local compaction replaces the transcript with the retained user and
// instruction messages followed by a user-role handoff, even with an empty
// model response. This boundary is not a receipt for any old tool.
pub(super) fn is_replacement(items: &[Value]) -> bool {
    let Some(index) = protocol::current_user_index(items) else {
        return false;
    };
    items[..index].iter().any(|v| v["role"] == "user")
        && items.iter().all(|v| {
            v.get("type").is_none_or(|t| t == "message")
                && matches!(v["role"].as_str(), Some("developer" | "system" | "user"))
                && v.get("call_id").is_none()
        })
        && protocol::message_text(&items[index]).is_ok_and(|texts| texts.first().is_some_and(|text|
            text.starts_with("Another language model started to solve this problem and produced a summary of its thinking process.")))
}

// Only text can become Codex's next context. If the agent ended with no
// answer, retain actual conversation excerpts, never a fabricated completion.
pub(super) fn finish_summary(
    output: &mut Vec<Value>,
    items: &[Value],
    body: &Value,
) -> Result<(), ServiceError> {
    let mut summary = output
        .iter()
        .filter(|item| item["type"] == "message")
        .filter_map(|item| item["content"].as_array())
        .flatten()
        .filter_map(|part| part["text"].as_str())
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if summary.is_empty() {
        let prior = &items[..protocol::current_user_index(items).unwrap_or(items.len())];
        let history = History::prepare(
            prior
                .iter()
                .filter(|item| !matches!(item["role"].as_str(), Some("system" | "developer"))),
            false,
            false,
            body,
        )?;
        history.append(&mut summary, &mut vec![], HISTORY_BYTES);
        if summary.is_empty() {
            return Err(ServiceError::new(
                502,
                "acp_summary_empty",
                "No conversation content was available for the summary",
            ));
        }
    }
    *output = vec![
        json!({"type":"message","role":"assistant","phase":"final_answer","status":"completed",
        "content":[{"type":"output_text","text":summary,"annotations":[]}]}),
    ];
    Ok(())
}

pub(super) fn platform_handoff(thread: uuid::Uuid) -> String {
    format!(
        "\n\nThis is a continuation of the same Codex conversation in a new or resumed native session. Use existing context and supplied history first. Only if more detail is needed, \
         read codex://threads/{thread} with mcp__codex_app__read_thread (threadId=\"{thread}\"). \
         If not listed, use tool_search for 'codex_app read_thread' and call_discovered_tool with the returned toolId. \
         Choose the page size for this request. Follow page.nextCursor with cursor and nextItemCursor with itemCursor as needed. \
         If a result is truncated, request smaller pages without tool outputs. Do not open temporary output files. \
         Use previous messages as background, never repeat completed actions, and answer the current user. \
         If a tool request has no result, its outcome is unknown. Verify the state before any further action. \
         If the tool is unavailable, use the available context and ask only for missing details needed to continue."
    )
}

/// Both ends can contain the important part of a multi-line request or log.
pub(super) fn excerpt(value: &str, bytes: usize) -> Cow<'_, str> {
    if value.len() <= bytes {
        return Cow::Borrowed(value);
    }
    if bytes < OMITTED.len() {
        return Cow::Borrowed("");
    }
    let side = (bytes - OMITTED.len()) / 2;
    let mut left = side;
    let mut right = value.len() - side;
    while !value.is_char_boundary(left) {
        left -= 1;
    }
    while !value.is_char_boundary(right) {
        right += 1;
    }
    Cow::Owned(format!("{}{OMITTED}{}", &value[..left], &value[right..]))
}

// Keep each line valid JSON. A very large result must not crowd out the
// preceding user request or prevent walking back to earlier turns.
fn tool_record(item: &Value, protected: &super::ProtectedCalls) -> Option<Value> {
    let id = item["call_id"].as_str().filter(|s| s.len() <= 256);
    let short = |v: &Value| excerpt(v.as_str().unwrap_or_default(), 2048).into_owned();
    Some(match item["type"].as_str()? {
        "tool_search_call" => json!({"historical_tool_search":short(&item["arguments"]["query"])}),
        "tool_search_output" => {
            json!({"historical_search_results":item["tools"].as_array()?.len()})
        }
        "function_call" if protected.contains(item) => json!({
            "historical_tool_request":short(&item["name"]),"call_id":id
        }),
        "function_call" | "custom_tool_call" => json!({
            "historical_tool_request":short(&item["name"]),"call_id":id,
            "arguments":short(item.get("arguments").unwrap_or(&item["input"]))
        }),
        "function_call_output" | "custom_tool_call_output" => {
            let out = &item["output"];
            let result = if let Some(text) = out.as_str() {
                json!(excerpt(text, 2048))
            } else if let Some(parts) = out.as_array() {
                let text = parts
                    .iter()
                    .filter_map(|part| part["text"].as_str())
                    .collect::<Vec<_>>();
                json!(excerpt(&text.join("\n"), 2048))
            } else {
                json!("[structured result]")
            };
            json!({"historical_tool_result":result,"call_id":id})
        }
        _ => return None,
    })
}

#[derive(Default)]
pub(super) struct History {
    // Selection priority is separate from delivery order.
    records: Vec<(usize, String, Vec<Value>)>,
}

impl History {
    pub(super) fn prepare<'a>(
        items: impl IntoIterator<Item = &'a Value>,
        images: bool,
        embedded: bool,
        body: &Value,
    ) -> Result<Self, ServiceError> {
        let protected = super::ProtectedCalls::for_request(body);
        let mut history = Self::default();
        let mut room = HISTORY_BYTES - START.len() - END.len();
        let mut tools = TOOLS_BYTES;
        let items: Vec<_> = items
            .into_iter()
            .filter(|v| v["phase"] != "commentary")
            .collect();
        let last_user = items.iter().rposition(|v| v["role"] == "user");
        let anchors = [
            last_user,
            items.iter().rposition(|v| v["role"] == "assistant"),
            items
                .iter()
                .position(|v| v["role"] == "user")
                .filter(|i| Some(*i) != last_user),
        ];
        let remaining = (0..items.len())
            .rev()
            .filter(|i| !anchors.contains(&Some(*i)));
        for index in anchors.into_iter().flatten().chain(remaining) {
            let item = items[index];
            if room < 64 {
                break;
            }
            let message = matches!(
                item["role"].as_str(),
                Some("user" | "assistant" | "developer" | "system")
            ) && item.get("type").is_none_or(|t| t == "message");
            let mut line = if message {
                let text = protocol::message_text(item)?;
                let max = if matches!(item["role"].as_str(), Some("user" | "assistant")) {
                    16 * 1024
                } else {
                    4096
                };
                let joined;
                let text = match text.as_slice() {
                    [s] => *s,
                    parts => {
                        joined = parts.join("\n");
                        &joined
                    }
                };
                // Escaping quotes and control characters can multiply a JSON
                // line's size. Shorten the text, never cut the serialized line.
                let mut limit = max;
                loop {
                    let encoded =
                        json!({"role":item["role"],"text":[excerpt(text, limit)]}).to_string();
                    if encoded.len() < max || limit <= 64 {
                        break encoded;
                    }
                    limit /= 2;
                }
            } else {
                if tools < 64 {
                    continue;
                }
                let Some(record) = tool_record(item, &protected) else {
                    continue;
                };
                let line = record.to_string();
                if line.len() + 1 > tools {
                    continue;
                }
                tools -= line.len() + 1;
                line
            };
            line.push('\n');
            if line.len() > room {
                continue;
            }
            room -= line.len();
            let media = acp_content::history_media(std::slice::from_ref(item), images, embedded)?;
            history.records.push((index, line, media));
        }
        Ok(history)
    }

    fn append(self, content: &mut String, media: &mut Vec<Value>, bytes: usize) {
        let mut room = bytes.saturating_sub(START.len() + END.len());
        let mut selected = Vec::new();
        for (index, line, parts) in self.records {
            if line.len() <= room {
                room -= line.len();
                selected.push((index, line, parts));
            }
        }
        if !selected.is_empty() {
            content.push_str(START);
            selected.sort_unstable_by_key(|(index, ..)| *index);
            for (_, line, parts) in selected {
                content.push_str(&line);
                media.extend(parts);
            }
            content.push_str(END);
        }
    }
}

// About 16k tokens of prose. When native usage is known, reserve room for
// the new task and its tools using the conservative one-byte/token estimate.
fn history_budget(context: &ContextGauge, current: usize) -> usize {
    let Some(window) = context.max_tokens else {
        return HISTORY_BYTES;
    };
    let reserve = window.div_ceil(4).max(16_000).min(window.div_ceil(2));
    window
        .saturating_sub(reserve)
        .saturating_sub(context.used_tokens.unwrap_or_default())
        .saturating_sub(current as u64)
        .min(HISTORY_BYTES as u64) as usize
}

/// The same framing is used for a fresh prompt and for a user message
/// accompanying live tool results. Truncate text before calculating lengths.
pub(super) fn turn(items: &[Value]) -> Result<String, ServiceError> {
    let mut frames = Vec::new();
    let mut room = PROMPT_BYTES - 1024;
    for (message, item) in items.iter().enumerate().rev() {
        if item.get("type").is_some_and(|kind| kind != "message") {
            continue;
        }
        let Some(role @ ("user" | "system" | "developer")) = item["role"].as_str() else {
            continue;
        };
        for (part, text) in protocol::message_text(item)?.into_iter().enumerate().rev() {
            if room < 160 {
                break;
            }
            let text = excerpt(text, room - 128);
            let frame = format!("Message begin role {role} message {message} part {part} UTF8 bytes {}\n{text}\nMessage end\n", text.len());
            room -= frame.len();
            frames.push(frame);
        }
    }
    frames.reverse();
    Ok(frames.concat())
}

pub(super) fn compose(
    body: &Value,
    header: &str,
    prompt: &str,
    suffix: &str,
    history: History,
    context: &ContextGauge,
) -> (String, Vec<Value>) {
    let mut text = String::from(header);
    // The structured output contract must remain intact.
    let format = protocol::with_output_format(body, String::new());
    let reserve = prompt.len() + suffix.len() + format.len();
    if let Some(instructions) = body["instructions"].as_str().filter(|s| !s.is_empty()) {
        let room = PROMPT_BYTES.saturating_sub(reserve + text.len() + 2);
        text.push_str(&excerpt(instructions, room));
        text.push_str("\n\n");
    }
    let current = reserve + text.len();
    let room = PROMPT_BYTES
        .saturating_sub(current)
        .min(history_budget(context, current));
    let mut media = Vec::new();
    history.append(&mut text, &mut media, room);
    text.push_str(prompt);
    text.push_str(&format);
    text.push_str(suffix);
    (text, media)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acp_prompt_protects_current_frames_from_old_logs_and_large_instructions() {
        let mut records = vec![json!({"role":"user","content":"old request"})];
        for i in 0..120 {
            records.push(json!({"type":"function_call_output","call_id":format!("cmd{i}"),"output":"日志".repeat(1100)}));
        }
        records.push(json!({"role":"assistant","content":"recent decision"}));
        records.push(json!({"role":"developer","content":"current environment"}));
        records.push(json!({"role":"user","content":[
            {"type":"input_text","text":"第一段🙂"},{"type":"input_text","text":"接下来呢？"}
        ]}));
        let (older, current) = protocol::recovery_turn(&records).unwrap();
        let turn = turn(current).unwrap();
        assert!(turn.contains("role developer message 0"));
        assert!(turn.contains("part 1 UTF8 bytes 15\n接下来呢？"));
        for size in [100, 120_000] {
            let history = History::prepare(older, false, false, &Value::Null).unwrap();
            let body = json!({"instructions":"规则".repeat(size),"text":{"format":{"type":"json_object"}}});
            let (text, _) = compose(
                &body,
                "header\n",
                &turn,
                "model info",
                history,
                &ContextGauge::default(),
            );
            assert!(text.len() <= PROMPT_BYTES);
            assert!(text.contains(&turn) && text.contains("Return a JSON object."));
            assert_eq!(text.matches("接下来呢？").count(), 1);
            if size == 100 {
                assert!(text.contains("recent decision"));
                assert!(text.contains("old request"));
                assert!(text.contains("cmd119"));
            }
        }
    }

    #[test]
    fn acp_prompt_handoff_retains_goal_progress_and_latest_turn_in_order() {
        let mut items = vec![json!({"role":"user","content":"initial goal"})];
        for n in 0..30 {
            items.push(
                json!({"role":"user","content":format!("noise-{n} {}", "数据".repeat(3000))}),
            );
        }
        items.push(json!({"role":"user","content":"latest direction"}));
        items.push(json!({"role":"assistant","content":"last decision"}));
        items.push(json!({"role":"assistant","phase":"commentary","content":"transient"}));
        items.push(json!({"type":"function_call","name":"exec_command","arguments":"check foo.rs","call_id":"a"}));
        items.push(json!({"type":"function_call_output","call_id":"a","output":"exit code 1"}));
        let history = History::prepare(&items, false, false, &Value::Null).unwrap();
        let (text, _) = compose(
            &json!({}),
            "",
            "continue",
            "",
            history,
            &ContextGauge::default(),
        );
        let mut offset = 0;
        for key in [
            "initial goal",
            "latest direction",
            "last decision",
            "check foo.rs",
            "exit code 1",
            "continue",
        ] {
            assert_eq!(text.matches(key).count(), 1);
            let index = text.find(key).unwrap();
            assert!(index > offset);
            offset = index;
        }
        assert!(!text.contains("transient") && !text.contains("noise-0 "));
        assert!(text.len() <= HISTORY_BYTES + "continue".len());
        let gauge = ContextGauge {
            max_tokens: Some(100_000),
            used_tokens: Some(73_000),
            estimated: false,
        };
        let history = History::prepare(&items, false, false, &Value::Null).unwrap();
        let (text, _) = compose(&json!({}), "", "continue", "", history, &gauge);
        assert!(text.len() <= 2000 && text.contains("initial goal") && text.ends_with("continue"));
    }

    #[test]
    fn acp_prompt_excludes_encrypted_arguments_from_history_and_summary() {
        let body = json!({"tools":[{"type":"function","name":"private_call",
            "parameters":{"properties":{"message":{"encrypted":true}}}}]});
        let items = [
            json!({"type":"function_call","name":"private_call","call_id":"a","arguments":"private-message"}),
            json!({"type":"function_call","name":"exec_command","call_id":"b","arguments":"git status"}),
        ];
        let mut output = vec![];
        finish_summary(&mut output, &items, &body).unwrap();
        let summary = output[0]["content"][0]["text"].as_str().unwrap();
        assert!(summary.contains("private_call") && summary.contains("git status"));
        assert!(!summary.contains("private-message"));
        assert_eq!(items[0]["arguments"], "private-message");
    }

    #[test]
    fn acp_prompt_keeps_utf8_boundaries_and_whole_records() {
        let text = format!("开头{}结尾", "🙂".repeat(60_000));
        let prompt = turn(&[json!({"role":"user","content":text})]).unwrap();
        assert!(prompt.contains("开头") && prompt.contains("结尾") && prompt.contains(OMITTED));
        assert!(prompt.len() < PROMPT_BYTES);
        let frames = prompt.lines().next().unwrap();
        let len = frames
            .split_whitespace()
            .last()
            .unwrap()
            .parse::<usize>()
            .unwrap();
        assert_eq!(
            prompt.len(),
            frames.len() + 1 + len + "\nMessage end\n".len()
        );
    }

    #[test]
    fn acp_prompt_skips_unavailable_old_files_without_skipping_the_remaining_attachments() {
        let items = [json!({"role":"user","content":[
            {"type":"input_text","text":"keep this"},
            {"type":"input_image","image_url":"https://expired.invalid/demo.png"},
            {"type":"input_file","file_id":"old-id"},
            {"type":"input_image","image_url":"data:image/png;base64,YQ=="}
        ]})];
        let history = History::prepare(&items, true, true, &Value::Null).unwrap();
        let (text, media) = compose(
            &json!({}),
            "",
            "new question",
            "",
            history,
            &ContextGauge::default(),
        );
        assert!(text.contains("keep this") && text.contains("new question"));
        assert!(!text.contains("expired.invalid"));
        assert_eq!(media.iter().filter(|m| m["type"] == "image").count(), 1);
        assert!(super::super::antigravity_acp::prompt_media(&items, true, true).is_err());
    }
}
