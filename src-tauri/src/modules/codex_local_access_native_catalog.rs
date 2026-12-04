// Public protocol catalogs expose known capabilities without bootstrap guesses.
fn native_public_model_entry(
    account: &CodexAccount,
    id: &str,
    upstream: &str,
    public_template: Option<&Value>,
    vision: bool,
) -> Value {
    let template = public_template.cloned().or_else(||account_model_template(account, upstream))
        .or_else(|| codex_protocol::known_codex_model_template(upstream));
    let window = account
        .api_model_context_windows
        .get(upstream)
        .copied()
        .filter(|n| *n > 0);
    let tools = !account.is_api_key_auth() || (template.is_some()
        && (!codex_protocol::is_deepseek_model(upstream)
            || codex_protocol::is_known_deepseek_model(upstream)));
    native_model_entry_from_metadata(id, template.as_ref(), window, vision, tools)
}

fn native_model_entry_from_metadata(
    id: &str,
    template: Option<&Value>,
    window: Option<i64>,
    vision: bool,
    tools: bool,
) -> Value {
    let mut entry = json!({"id":id,"object":"model","created":0,"owned_by":"configured-upstream"});
    let mut capabilities = vec!["completion"];
    if tools {
        capabilities.push("tools");
    }
    if vision {
        capabilities.push("vision");
    }
    let levels = template
        .and_then(|template| template["supported_reasoning_levels"].as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().or_else(|| item["effort"].as_str()))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if levels.iter().any(|level| level != "none") {
        capabilities.push("thinking");
    }
    entry["capabilities"] = json!(capabilities);
    entry["model_info"] = json!({"upstream_id":id,"supported_reasoning_efforts":levels,"input_modalities":if vision {vec!["text","image"]} else {vec!["text"]}});
    if let Some(template) = template {
        for field in ["display_name", "description"] {
            if let Some(value) = template.get(field) {
                entry[field] = value.clone();
            }
        }
        if let Some(effort) = template.get("default_reasoning_level") {
            entry["model_info"]["default_reasoning_effort"] = effort.clone();
        }
    }
    if let Some(window) = window.or_else(|| {
        template
            .and_then(|template| template["context_window"].as_i64())
            .filter(|n| *n > 0)
    }) {
        entry["context_length"] = json!(window);
        entry["model_info"]["context_length"] = json!(window);
    }
    entry
}
