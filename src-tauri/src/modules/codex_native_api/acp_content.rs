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
