//! Project client-injected receipts onto the public HTTP input schema.
//! Only mutate an outbound copy, never the saved history or a native socket frame.
use serde_json::{json, Value};

pub(super) fn normalize_external_results(body: &mut Value) {
    let Some(items) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    for item in items {
        if item["type"] != "function_call_output"
            || !match item.get("call_id") {
                None | Some(Value::Null) => true,
                Some(Value::String(id)) => id.trim().is_empty(),
                _ => false,
            }
        {
            continue;
        }
        let label = ["namespace", "name"]
            .into_iter()
            .filter_map(|key| item[key].as_str().filter(|text| !text.is_empty()))
            .collect::<Vec<_>>()
            .join(".");
        // This is protocol context, not a UI label or a model-issued tool call.
        let marker = if label.is_empty() {
            "[External tool result]".to_owned()
        } else {
            format!("[External tool result: {label}]")
        };
        let content = match item.get("output") {
            Some(Value::String(output)) => {
                vec![json!({"type":"input_text","text":format!("{marker}\n{output}")})]
            }
            Some(Value::Array(parts))
                if parts.iter().all(|part| {
                    matches!(
                        part["type"].as_str(),
                        Some("input_text" | "input_image" | "input_file")
                    )
                }) =>
            {
                let mut content = Vec::with_capacity(parts.len() + 1);
                content.push(json!({"type":"input_text","text":marker}));
                content.extend(parts.iter().cloned());
                content
            }
            // Malformed payloads and private encrypted parts retain their
            // validation errors; never turn missing data into a successful result.
            _ => continue,
        };
        *item = json!({"type":"message","role":"user","content":content});
    }
}
