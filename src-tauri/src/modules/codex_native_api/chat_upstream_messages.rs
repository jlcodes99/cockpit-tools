use super::{content_to_chat, incompatible, invalid, tools::ToolContext, ServiceError};
use serde_json::{json, Value};
use std::collections::HashSet;

fn merge_reasoning(existing: &mut String, incoming: &str) {
    if incoming.trim().is_empty() || existing.trim() == incoming.trim() {
        return;
    }
    if existing.trim().is_empty() || existing == "[reasoning unavailable]" {
        *existing = incoming.into();
    } else if incoming != "[reasoning unavailable]" {
        existing.push_str("\n\n");
        existing.push_str(incoming);
    }
}

pub(super) fn convert(
    body: &Value,
    context: &ToolContext,
    native: bool,
) -> Result<Vec<Value>, ServiceError> {
    let mut messages = Vec::new();
    if let Some(instructions) = body["instructions"].as_str() {
        if !instructions.is_empty() {
            messages.push(json!({"role":"system","content":instructions}));
        }
    }
    let input = match body.get("input") {
        Some(Value::String(s)) => vec![json!({"role":"user","content":s})],
        Some(Value::Array(items)) => items.clone(),
        None => Vec::new(),
        _ => return Err(invalid("input", "expected text or an array")),
    };
    let outputs: HashSet<String> = input
        .iter()
        .filter(|i| {
            matches!(
                i["type"].as_str(),
                Some("function_call_output" | "custom_tool_call_output")
            )
        })
        .filter_map(|i| i["call_id"].as_str().map(str::to_owned))
        .collect();
    let mut awaiting = HashSet::<String>::new();
    let mut deferred = Vec::new();
    let mut attachments = Vec::new();
    let mut reasoning = String::new();
    for item in input {
        match item["type"].as_str().unwrap_or("message") {
            "additional_tools" => {}
            "reasoning" => {
                if item.get("encrypted_content").is_some_and(|v| !v.is_null()) {
                    return Err(incompatible(
                        "input.encrypted_content",
                        "encrypted reasoning belongs to the original Responses upstream",
                    ));
                }
                let text = item["summary"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|part| part["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("");
                merge_reasoning(
                    &mut reasoning,
                    if text.is_empty() && !native {
                        "[reasoning unavailable]"
                    } else {
                        &text
                    },
                );
            }
            "function_call" | "custom_tool_call" => {
                let custom = item["type"] == "custom_tool_call";
                let name = context.canonical(
                    item["name"].as_str().unwrap_or(""),
                    item["namespace"].as_str(),
                );
                let mut call = json!({"id":item["call_id"],"type":if custom && native {"custom"}else{"function"}});
                if custom && native {
                    call["custom"] = json!({"name":name,"input":item["input"]});
                } else {
                    call["function"] = json!({"name":name,"arguments":if custom {json!({"input":item["input"].as_str().unwrap_or("")}).to_string()}else{item["arguments"].as_str().unwrap_or("").to_owned()}});
                }
                if let Some(extra_content) = item.get("extra_content") {
                    call["extra_content"] = extra_content.clone();
                }
                merge_reasoning(
                    &mut reasoning,
                    item["reasoning_content"].as_str().unwrap_or(""),
                );
                if !messages
                    .last()
                    .is_some_and(|m: &Value| m["role"] == "assistant")
                {
                    messages.push(json!({"role":"assistant","tool_calls":[]}));
                }
                let last = messages.last_mut().unwrap();
                if !last["tool_calls"].is_array() {
                    last["tool_calls"] = json!([]);
                }
                last["tool_calls"].as_array_mut().unwrap().push(call);
                if !reasoning.is_empty() {
                    let mut combined = last["reasoning_content"].as_str().unwrap_or("").to_owned();
                    merge_reasoning(&mut combined, &reasoning);
                    last["reasoning_content"] = json!(combined);
                    reasoning.clear();
                }
                if let Some(id) = item["call_id"].as_str() {
                    if outputs.contains(id) {
                        awaiting.insert(id.into());
                    }
                }
            }
            "function_call_output" | "custom_tool_call_output" => {
                let output = item
                    .get("output")
                    .ok_or_else(|| invalid("input.output", "missing tool output"))?;
                let content = if native {
                    content_to_chat(output)?
                } else {
                    tool_content(
                        output,
                        &item["call_id"],
                        item["type"] == "custom_tool_call_output",
                        &mut attachments,
                    )?
                };
                messages
                    .push(json!({"role":"tool","tool_call_id":item["call_id"],"content":content}));
                if let Some(id) = item["call_id"].as_str() {
                    awaiting.remove(id);
                }
                if awaiting.is_empty() {
                    if !attachments.is_empty() {
                        messages.push(
                            json!({"role":"user","content":std::mem::take(&mut attachments)}),
                        );
                    }
                    messages.append(&mut deferred);
                }
            }
            "message" => {
                let role = item["role"]
                    .as_str()
                    .ok_or_else(|| invalid("input.role", "expected a role"))?;
                if role != "assistant" && !reasoning.is_empty() {
                    let message = json!({"role":"assistant","content":"","reasoning_content":std::mem::take(&mut reasoning)});
                    if awaiting.is_empty() {
                        messages.push(message);
                    } else {
                        deferred.push(message);
                    }
                }
                let role = if role == "developer" {
                    if native {
                        "system"
                    } else {
                        "user"
                    }
                } else {
                    role
                };
                let mut message = json!({"role":role,"content":content_to_chat(item.get("content").unwrap_or(&json!("")))?});
                if role == "assistant" {
                    merge_reasoning(
                        &mut reasoning,
                        item["reasoning_content"].as_str().unwrap_or(""),
                    );
                    if !reasoning.is_empty() {
                        message["reasoning_content"] = json!(std::mem::take(&mut reasoning));
                    }
                }
                if awaiting.is_empty() {
                    messages.push(message);
                } else {
                    deferred.push(message);
                }
            }
            _ => {
                return Err(incompatible(
                    "input.type",
                    "this native Responses item cannot be replayed to a Chat upstream",
                ))
            }
        }
    }
    if !reasoning.is_empty() {
        let message = json!({"role":"assistant","content":"","reasoning_content":reasoning});
        if awaiting.is_empty() {
            messages.push(message);
        } else {
            deferred.push(message);
        }
    }
    messages.append(&mut deferred);
    Ok(messages)
}

// Only unwrap the legacy JSON-encoded image list when every part is valid.
// A tool is otherwise free to return arbitrary JSON as literal text.
fn encoded_images(raw: &str) -> Option<Value> {
    if !raw.trim_start().starts_with('[') {
        return None;
    }
    let value: Value = serde_json::from_str(raw).ok()?;
    let mut image = false;
    for part in value.as_array()? {
        match part["type"].as_str()? {
            "input_text" | "text" | "output_text" if part["text"].is_string() => {}
            "input_image" | "image_url" => {
                let url = &part["image_url"];
                let src = url.as_str().or_else(|| url["url"].as_str())?;
                let valid = if let Some(data) = src.strip_prefix("data:image/") {
                    data.split_once(";base64,").is_some_and(|(mime, bytes)| {
                        use base64::Engine;
                        !mime.is_empty()
                            && !bytes.is_empty()
                            && base64::engine::general_purpose::STANDARD
                                .decode(bytes)
                                .is_ok()
                    })
                } else {
                    url::Url::parse(src)
                        .is_ok_and(|url| matches!(url.scheme(), "https" | "http") && url.has_host())
                };
                if !valid
                    || part
                        .get("detail")
                        .or_else(|| url.get("detail"))
                        .is_some_and(|v| {
                            !matches!(v.as_str(), Some("auto" | "high" | "low" | "original"))
                        })
                {
                    return None;
                }
                image = true;
            }
            _ => return None,
        }
    }
    image.then_some(value)
}

fn tool_content(
    output: &Value,
    call_id: &Value,
    custom: bool,
    attachments: &mut Vec<Value>,
) -> Result<Value, ServiceError> {
    let decoded = output.as_str().and_then(encoded_images);
    let Some(parts) = decoded.as_ref().unwrap_or(output).as_array() else {
        return Ok(if output.is_string() {
            output.clone()
        } else {
            json!(output.to_string())
        });
    };
    if !custom
        && !parts.iter().any(|p| {
            matches!(
                p["type"].as_str(),
                Some("input_image" | "image_url" | "input_file")
            )
        })
    {
        return Ok(json!(output.to_string()));
    }
    let mut text = String::new();
    let start = attachments.len();
    for part in parts {
        match part["type"].as_str() {
            Some("text" | "input_text" | "output_text") if part["text"].is_string() => {
                text.push_str(part["text"].as_str().unwrap());
            }
            Some("input_image" | "input_file" | "image_url") => {
                let media = if part["type"] == "image_url" {
                    if let Some(src) = part["image_url"].as_str() {
                        let mut image = json!({"type":"image_url","image_url":{"url":src}});
                        if let Some(detail) = part.get("detail") {
                            image["image_url"]["detail"] = detail.clone();
                        }
                        image
                    } else if part["image_url"]["url"].is_string() {
                        part.clone()
                    } else {
                        return Err(invalid("image_url", "missing tool image URL"));
                    }
                } else {
                    let mut value = content_to_chat(&json!([part]))?;
                    value[0].take()
                };
                if attachments.len() == start {
                    attachments.push(json!({"type":"text","text":format!("Tool call {}:", call_id.as_str().unwrap_or_default())}));
                }
                attachments.push(media);
            }
            _ if part.is_string() => text.push_str(part.as_str().unwrap()),
            _ => {
                attachments.truncate(start);
                return Ok(json!(output.to_string()));
            }
        }
    }
    if attachments.len() > start && text.is_empty() {
        text.push_str("[Tool attachments follow in the next user message.]");
    }
    Ok(json!(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_json_is_never_reinterpreted_as_partial_media() {
        for raw in [
            r#"[{"type":"image_url","name":"photo.png"}]"#,
            r#"[{"type":"input_image","image_url":"status"}]"#,
            r#"[{"type":"input_image","image_url":"https://example.com/a","detail":"other"}]"#,
            r#"[{"type":"input_image","image_url":"https://example.com/a"},{"type":"dir"}]"#,
        ] {
            let mut media = vec![];
            assert_eq!(
                tool_content(&json!(raw), &json!("call"), false, &mut media).unwrap(),
                raw
            );
            assert!(media.is_empty());
        }
    }

    #[test]
    fn media_follows_the_complete_tool_batch_before_deferred_user_text() {
        let media = json!([{"type":"input_image","image_url":"data:image/png;base64,AA=="}]);
        let body = json!({"input":[
            {"type":"function_call","name":"inspect","call_id":"a","arguments":"{}"},
            {"type":"function_call","name":"inspect","call_id":"b","arguments":"{}"},
            {"type":"function_call_output","call_id":"a","output":media.to_string()},
            {"type":"message","role":"user","content":"next"},
            {"type":"function_call_output","call_id":"b","output":[{"type":"input_text","text":"result"},media[0]]}
        ]});
        let m = convert(&body, &ToolContext::default(), false).unwrap();
        assert_eq!(m.len(), 5);
        assert!(m[1]["content"].is_string());
        assert_eq!(m[2]["content"], "result");
        assert_eq!(m[3]["role"], "user");
        assert_eq!(m[3]["content"][0]["text"], "Tool call a:");
        assert_eq!(m[3]["content"][2]["text"], "Tool call b:");
        assert_eq!(
            m[3]["content"][3]["image_url"]["url"],
            media[0]["image_url"]
        );
        assert_eq!(m[4]["content"], "next");
    }
}
