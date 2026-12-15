//! Keep tool media out of text. WorkBuddy consumes chat content parts, while
//! Antigravity's MCP endpoint consumes MCP content blocks.
use super::{antigravity_acp::inline_data, contract::ServiceError};
use serde_json::{json, Value};

pub(super) fn tool_output(
    value: &Value,
    antigravity: bool,
    context: Option<&str>,
) -> Result<Value, ServiceError> {
    if let Some(text) = value.as_str() {
        return Ok(match context {
            Some(note) => json!(format!("{text}\n\nCodex runtime context\n{note}")),
            None => value.clone(),
        });
    }
    let Some(parts) = value.as_array() else {
        return Ok(if let Some(note) = context {
            json!([{"type":"text","text":value.to_string()},{"type":"text","text":note}])
        } else {
            value.clone()
        });
    };
    let mut out = Vec::with_capacity(parts.len());
    for part in parts {
        let block = match part["type"].as_str() {
            Some("input_text" | "output_text" | "text") => {
                json!({"type":"text","text":part["text"]})
            }
            Some("input_image" | "image_url") => {
                let image = &part["image_url"];
                let url = image.as_str().or_else(|| image["url"].as_str());
                let (mime, data) = inline_data(url)?;
                if !mime.starts_with("image/") {
                    return Err(unsupported());
                }
                if antigravity {
                    json!({"type":"image","mimeType":mime,"data":data})
                } else {
                    let mut image = json!({"url":url});
                    if let Some(detail) = part["detail"].as_str() {
                        image["detail"] = json!(detail);
                    }
                    json!({"type":"image_url","image_url":image})
                }
            }
            Some("input_audio") if antigravity => {
                let (mime, data) = inline_data(part["audio_url"].as_str())?;
                if !mime.starts_with("audio/") {
                    return Err(unsupported());
                }
                json!({"type":"audio","mimeType":mime,"data":data})
            }
            Some("input_file") if antigravity => {
                let (mime, data) = inline_data(part["file_data"].as_str())?;
                let name = part["filename"].as_str().unwrap_or("attachment");
                json!({"type":"resource","resource":{"uri":format!("attachment://codex/{}",urlencoding::encode(name)),"mimeType":mime,"blob":data}})
            }
            Some("input_file") => {
                use base64::Engine;
                let (mime, data) = inline_data(part["file_data"].as_str())?;
                if !mime.starts_with("text/") {
                    return Err(unsupported());
                }
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(data)
                    .map_err(|_| unsupported())?;
                let text = String::from_utf8(bytes).map_err(|_| unsupported())?;
                json!({"type":"input_file","filename":part["filename"],"text":text})
            }
            Some("input_audio" | "encrypted_content") => return Err(unsupported()),
            _ if antigravity => json!({"type":"text","text":part.to_string()}),
            _ => part.clone(),
        };
        out.push(block);
    }
    if let Some(note) = context {
        out.push(json!({"type":"text","text":format!("Codex runtime context\n{note}")}));
    }
    Ok(Value::Array(out))
}

fn unsupported() -> ServiceError {
    ServiceError::new(
        400,
        "acp_tool_content_unsupported",
        "The tool ran but its media format cannot be forwarded. Use a supported output format.",
    )
}

pub(super) fn tool_reply(output: &Value, antigravity: bool, context: Option<&str>) -> Value {
    if output["isError"] == true || output["status"] == "error" {
        let message = output["error"]["message"]
            .as_str()
            .or_else(|| output["message"].as_str())
            .or_else(|| output["content"][0]["text"].as_str())
            .or_else(|| output["error"].as_str())
            .unwrap_or("Codex reported a tool error");
        return json!({"status":"error","error":{"message":message}});
    }
    match tool_output(output, antigravity, context) {
        Ok(output) => json!({"status":"success","output":output}),
        Err(e) => json!({"status":"error","error":{"message":e.message}}),
    }
}

/// DelegateTool wraps the result twice. Images inside that wrapper are
/// tokenized as JSON text. Submit them as ACP image blocks before releasing
/// the pending tool, preserving the order of text, results and images.
pub(super) fn workbuddy_images(reply: &mut Value) -> Option<Vec<Value>> {
    let parts = reply.get_mut("output")?.as_array_mut()?;
    let mut images = Vec::new();
    for part in parts {
        if part["type"] != "image_url" { continue; }
        let (mime, data) = inline_data(part["image_url"]["url"].as_str()).ok()?;
        images.push(json!({"type":"image","mimeType":mime,"data":data}));
        *part = json!({"type":"text","text":format!("[Tool image {} supplied via ACP]",images.len())});
    }
    (!images.is_empty()).then_some(images)
}

/// A native Antigravity permission handoff has no open MCP reply. Send
/// its result in the next prompt, without serializing pixels into text.
pub(super) fn native_receipt(output: &Value, prompt: &str) -> (String, Vec<Value>) {
    let mut blocks = vec![];
    let mut reply = tool_reply(output, true, None);
    let summary = if take_image_receipt(&mut reply, &mut blocks) {
        "See attached tool result.".into()
    } else if reply["status"] == "error" {
        reply["error"].to_string()
    } else {
        output.to_string()
    };
    let text = format!("Codex handled the last native operation in the client workspace. Its actual result follows as data: {}. Do not repeat this operation. Respect errors or denials. Continue the original task with the registered Codex tools and give the user a final answer.\n{}",
        super::acp_prompt::excerpt(&summary,64_000), prompt);
    (text, blocks)
}

/// Preserve mixed output and ordering. The caller resumes the same ACP
/// session with the original blocks after the pending prompt stops.
pub(super) fn take_image_receipt(reply: &mut Value, blocks: &mut Vec<Value>) -> bool {
    let Some(parts) = reply.get_mut("output").and_then(Value::as_array_mut) else { return false };
    if !parts.iter().any(|p| p["type"] == "image")
        || !parts.iter().all(|p| matches!(p["type"].as_str(),Some("text" | "image"))) {
        return false;
    }
    blocks.append(parts);
    parts.push(json!({"type":"text","text":"Codex completed this tool. Its result follows in this session. End this step without repeating the call."}));
    true
}

/// Antigravity writes MCP image blocks to an agent-side media directory
/// instead of passing pixels to Gemini. Deliver the original image as a
/// prompt attachment in the same session, without enabling file access.
pub(super) fn stage_mcp_images(reply: &mut Value, images: &mut Vec<Value>) {
    let Some(parts) = reply.get_mut("output").and_then(Value::as_array_mut) else { return };
    for part in parts {
        if part["type"] != "image" { continue; }
        let marker = json!({"type":"text","text":format!(
            "[Image {} will follow as an attachment in this session. End this step now. Do not repeat the tool call or attempt file access.]", images.len()+1
        )});
        images.push(std::mem::replace(part, marker));
    }
}

pub(super) fn history_media(
    items: &[Value],
    images: bool,
    embedded: bool,
) -> Result<Vec<Value>, ServiceError> {
    let mut media = Vec::new();
    for item in items {
        let content = if item["role"] == "user" {
            &item["content"]
        } else if matches!(
            item["type"].as_str(),
            Some("function_call_output" | "custom_tool_call_output")
        ) {
            &item["output"]
        } else {
            continue;
        };
        for part in content.as_array().into_iter().flatten() {
            if (part["type"] == "input_image" && images)
                || (part["type"] == "input_file" && embedded)
            {
                let source = json!({"role":"user","content":[part]});
                match super::antigravity_acp::prompt_media(&[source], images, embedded) {
                    Ok(parts) => media.extend(parts),
                    // Old Codex entries can contain an expired image URL or
                    // only a file ID. Do not fetch it or reject a new turn.
                    Err(e) if e.code == "antigravity_acp_media_invalid" => {
                        media.push(json!({"type":"text","text":"[Historical attachment unavailable]"}));
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }
    Ok(media)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn antigravity_native_receipts_keep_real_images_and_denials() {
        let (text, blocks) = native_receipt(&json!([
            {"type":"input_text","text":"received"},
            {"type":"input_image","image_url":"data:image/png;base64,YQ=="}
        ]), "next");
        assert!(text.ends_with("next") && !text.contains("base64"));
        assert_eq!(blocks[0]["text"], "received");
        assert_eq!(blocks[1]["data"], "YQ==");
        let (text, blocks) = native_receipt(&json!({"status":"error","message":"denied by user"}),"");
        assert!(text.contains("denied by user") && blocks.is_empty());
    }

    #[test]
    fn antigravity_mcp_keeps_multiple_images_and_text_in_one_result() {
        let mut reply = tool_reply(&json!([
            {"type":"input_image","image_url":"data:image/png;base64,YQ=="},
            {"type":"input_text","text":"actual result"},
            {"type":"input_image","image_url":"data:image/jpeg;base64,Yg=="}
        ]),true,None);
        let mut blocks = Vec::new();
        assert!(take_image_receipt(&mut reply, &mut blocks));
        assert!(!take_image_receipt(&mut reply, &mut blocks));
        assert!(!reply.to_string().contains("YQ=="));
        assert_eq!(json!(blocks),json!([
            {"type":"image","mimeType":"image/png","data":"YQ=="},
            {"type":"text","text":"actual result"},
            {"type":"image","mimeType":"image/jpeg","data":"Yg=="}
        ]));
    }

    #[test]
    fn antigravity_text_receipts_and_parallel_images_remain_separate() {
        let mut blocks = Vec::new();
        let mut reply = tool_reply(&json!("plain text"), true, None);
        assert!(!take_image_receipt(&mut reply, &mut blocks));
        assert_eq!(reply["output"], "plain text");
        let mut reply = tool_reply(&json!([
            {"type":"input_text","text":"keep this"},
            {"type":"input_image","image_url":"data:image/png;base64,YQ=="}
        ]), true, None);
        stage_mcp_images(&mut reply, &mut blocks);
        stage_mcp_images(&mut reply, &mut blocks);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["data"], "YQ==");
        assert_eq!(reply["output"][0]["text"], "keep this");
    }

    #[test]
    fn delegated_images_do_not_enter_workbuddy_text() {
        let part = json!({"type":"input_image","image_url":"data:image/png;base64,YQ=="});
        let output = json!([part, {"type":"input_text","text":"caption"}, part]);
        let mut reply = tool_reply(&output, false, Some("ctx"));
        let images = workbuddy_images(&mut reply).unwrap();
        assert_eq!(images.len(), 2);
        assert_eq!(images[0],json!({"type":"image","mimeType":"image/png","data":"YQ=="}));
        assert!(!reply.to_string().contains("base64"));
        assert_eq!(reply["output"][1]["text"], "caption");
        assert!(reply.to_string().contains("ctx"));
        assert!(workbuddy_images(&mut reply).is_none());
    }

    #[test]
    fn acp_images_stay_structured_with_runtime_context() {
        let data = json!([{"type":"input_text","text":"exit 1"},{"type":"input_image","image_url":"data:image/png;base64,YQ==","detail":"high"}]);
        let wb = tool_output(&data, false, Some("sessions")).unwrap();
        assert_eq!(wb[1]["image_url"]["url"], data[1]["image_url"]);
        let ag = tool_output(&data, true, Some("sessions")).unwrap();
        assert_eq!(
            ag[1],
            json!({"type":"image","mimeType":"image/png","data":"YQ=="})
        );
        for out in [ag, wb] {
            assert_eq!(out[0]["text"], "exit 1");
            assert!(out[2]["text"].as_str().unwrap().ends_with("sessions"));
        }
        assert_eq!(
            tool_reply(
                &json!([{"type":"input_image","image_url":"bad"}]),
                true,
                None
            )["status"],
            "error"
        );
        assert_eq!(
            tool_reply(
                &json!({"isError":true,"content":[{"text":"denied"}]}),
                false,
                None
            )["error"]["message"],
            "denied"
        );
    }
}
