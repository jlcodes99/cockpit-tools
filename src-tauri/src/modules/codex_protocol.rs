use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

const REASONING_ENCRYPTED_CONTENT_INCLUDE: &str = "reasoning.encrypted_content";
const CODEX_AUTO_REVIEW_MODEL_ID: &str = "codex-auto-review";
const CODEX_RESERVE_MODEL_ID: &str = "gpt-reserve";
const CODEX_RESERVE_TEMPLATE_MODEL_ID: &str = "gpt-5.6-luna";
/// 额度兜底模型对客户端展示的名称（跟随官方 5.6 命名）。
pub(crate) const CODEX_RESERVE_DISPLAY_NAME: &str = "GPT-5.6 Reserve";
const CODEX_MODEL_CATALOG_TEMPLATE_SLUG: &str = "gpt-5.6-sol";
const CODEX_INPUT_ITEM_ID_LIMIT: usize = 64;
/// Codex 客户端模型目录统一的压缩格式哈希（comp_hash）。
///
/// 各模型带不同 comp_hash 时，客户端在切换模型后会触发 PreTurn 自动压缩
/// （`run_auto_compact{reason=CompHashChanged}`），与当前 token 用量无关；
/// 统一为最新官方值即可避免混合模型目录内切换模型被强制重建上下文。
pub(crate) const CODEX_CLIENT_COMP_HASH: &str = "3000";
pub(crate) const DEFAULT_CONTEXT_WINDOW: i64 = 272_000;
/// 未知 / 自定义 Codex 模型的兜底上限。
///
/// 兜底不再声明 1M 上限：1M 级上下文属于具体模型的真实能力值，只能来自模型目录或
/// 用户显式覆盖；兜底一律与 `DEFAULT_CONTEXT_WINDOW` 保持一致，避免客户端按 1M
/// 上报所有第三方模型。
const DEFAULT_MAX_CONTEXT_WINDOW: i64 = DEFAULT_CONTEXT_WINDOW;
const LOCAL_PROXY_BYPASS_HOSTS: [&str; 5] =
    ["127.0.0.1", "127.0.0.0/8", "localhost", "::1", "::1/128"];

/// Codex 客户端「上下文 / 压缩」统一口径：压缩阈值固定取上下文窗口的 90%。
pub(crate) const AUTO_COMPACT_RATIO_PERCENT: i64 = 90;

/// 按统一口径派生自动压缩阈值：`context_window * 90 / 100`（整数除法，向下取整）。
///
/// 例：`516000 -> 464400`、`1000000 -> 900000`、`272000 -> 244800`、`128000 -> 115200`。
/// 非正输入返回 0，调用方据此判断「无法派生」。
pub(crate) fn derived_auto_compact_token_limit(context_window: i64) -> i64 {
    if context_window <= 0 {
        return 0;
    }
    context_window.saturating_mul(AUTO_COMPACT_RATIO_PERCENT) / 100
}

/// 为单个模型条目补齐压缩阈值：声明了 `context_window` 但缺少、非正或大于等于窗口的
/// 压缩阈值时，按统一口径派生写入；合法的显式阈值保持原样。
pub(crate) fn ensure_model_auto_compact_limit(object: &mut Map<String, Value>) -> bool {
    let Some(context_window) = object
        .get("context_window")
        .and_then(Value::as_i64)
        .filter(|value| *value > 0)
    else {
        return false;
    };
    let existing = object
        .get("auto_compact_token_limit")
        .and_then(Value::as_i64)
        .filter(|value| *value > 0);
    // 已声明的压缩阈值必须小于上下文窗口，否则视为无效并重新派生。
    if existing.is_some_and(|value| value < context_window) {
        return false;
    }
    object.insert(
        "auto_compact_token_limit".to_string(),
        json!(derived_auto_compact_token_limit(context_window)),
    );
    true
}

/// 为整个 Codex 客户端模型目录补齐压缩阈值（统一口径的收口点）。
///
/// 只要条目声明了 `context_window > 0`，就必定带 `auto_compact_token_limit`；
/// 内置模板、`gpt-reserve`、模板回落条目与外部覆盖都不再留空。
pub(crate) fn ensure_client_model_auto_compact_limits(catalog: &mut Value) -> bool {
    let Some(models) = catalog.get_mut("models").and_then(Value::as_array_mut) else {
        return false;
    };
    let mut changed = false;
    for model in models {
        if let Some(object) = model.as_object_mut() {
            changed |= ensure_model_auto_compact_limit(object);
        }
    }
    changed
}

pub fn merge_local_no_proxy(raw: &str) -> String {
    let mut seen = HashSet::new();
    let mut items = Vec::new();

    for item in raw.split(',') {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            items.push(trimmed.to_string());
        }
    }

    for host in LOCAL_PROXY_BYPASS_HOSTS {
        if seen.insert(host.to_ascii_lowercase()) {
            items.push(host.to_string());
        }
    }

    items.join(",")
}

pub fn is_codex_client_models_request(target: &str) -> bool {
    let Some(query) = target.split_once('?').map(|(_, query)| query) else {
        return false;
    };

    query.split('&').any(|pair| {
        pair.split_once('=')
            .map(|(key, _)| key)
            .unwrap_or(pair)
            .eq_ignore_ascii_case("client_version")
    })
}

pub fn build_codex_client_models_response(model_ids: &[String]) -> Value {
    let models = model_ids
        .iter()
        .enumerate()
        .map(|(index, model_id)| build_codex_client_model(model_id, index))
        .collect::<Vec<_>>();

    json!({ "models": models })
}

pub fn build_codex_client_models_response_with_model_definitions(
    definitions: &[(String, String)],
) -> Value {
    let definitions = definitions
        .iter()
        .map(|(model_id, display_name)| (model_id.clone(), display_name.clone(), None))
        .collect::<Vec<_>>();
    build_codex_client_models_response_with_model_definitions_and_reasoning(&definitions)
}

pub fn build_codex_client_models_response_with_model_definitions_and_reasoning(
    definitions: &[(String, String, Option<Vec<String>>)],
) -> Value {
    let models = definitions
        .iter()
        .enumerate()
        .map(|(index, (model_id, display_name, reasoning_efforts))| {
            let mut model = build_codex_client_model(model_id, index);
            if let Some(object) = model.as_object_mut() {
                object.insert(
                    "display_name".to_string(),
                    Value::String(display_name.clone()),
                );
                object.insert(
                    "description".to_string(),
                    Value::String(display_name.clone()),
                );
                if let Some(reasoning_efforts) = reasoning_efforts {
                    apply_reasoning_effort_override(object, reasoning_efforts);
                }
            }
            model
        })
        .collect::<Vec<_>>();
    json!({ "models": models })
}

pub fn apply_model_context_overrides(
    catalog: &mut Value,
    definitions: &[(String, Option<i64>, Option<i64>)],
) {
    let Some(models) = catalog.get_mut("models").and_then(Value::as_array_mut) else {
        return;
    };
    for model in models {
        let Some(slug) = model
            .get("slug")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        let Some((_, context_window, auto_compact_token_limit)) = definitions
            .iter()
            .find(|(model_id, _, _)| model_id.trim().eq_ignore_ascii_case(slug))
        else {
            continue;
        };
        let Some(object) = model.as_object_mut() else {
            continue;
        };
        // 上下文窗口与压缩阈值必须成对出现：只给了压缩阈值属于半边配置，直接忽略，
        // 保持「跟随官方」语义（客户端继续使用官方目录值）。
        let Some(context_window) = context_window.filter(|value| *value > 0) else {
            continue;
        };
        object.insert("context_window".to_string(), json!(context_window));
        object.insert("max_context_window".to_string(), json!(context_window));
        let auto_compact_token_limit = auto_compact_token_limit
            .filter(|value| *value > 0 && *value < context_window)
            .unwrap_or_else(|| derived_auto_compact_token_limit(context_window));
        object.insert(
            "auto_compact_token_limit".to_string(),
            json!(auto_compact_token_limit),
        );
    }
}

/// Offer Reserve for explicit selection regardless of current account quota.
/// Luna is a capability fallback only; dispatch still checks account eligibility.
pub(crate) fn ensure_codex_reserve_fallback(catalog: &mut Value) {
    let Some(models) = catalog.get_mut("models").and_then(Value::as_array_mut) else {
        return;
    };
    if let Some(reserve) = models.iter_mut().find(|model| {
        model["slug"]
            .as_str()
            .is_some_and(|slug| slug.eq_ignore_ascii_case(CODEX_RESERVE_MODEL_ID))
    }) {
        reserve["visibility"] = json!("list");
        return;
    }
    let reserve = build_codex_client_model(CODEX_RESERVE_MODEL_ID, models.len());
    models.push(reserve);
}

pub(crate) const CODEX_REASONING_EFFORT_ORDER: &[&str] =
    &["low", "medium", "high", "xhigh", "max", "ultra"];

pub(crate) fn canonical_reasoning_level_entry(effort: &str) -> Value {
    let catalog = codex_client_model_catalog();
    if let Some(models) = catalog.get("models").and_then(Value::as_array) {
        if let Some(level) = models.iter().find_map(|model| {
            model
                .get("supported_reasoning_levels")
                .and_then(Value::as_array)?
                .iter()
                .find(|entry| entry.get("effort").and_then(Value::as_str) == Some(effort))
                .cloned()
        }) {
            return level;
        }
    }
    let description = match effort {
        "low" => "Fast responses with lighter reasoning",
        "medium" => "Balances speed and reasoning depth for everyday tasks",
        "high" => "Greater reasoning depth for complex problems",
        "xhigh" => "Extra high reasoning depth for complex problems",
        "max" => "Maximum reasoning depth for the hardest problems",
        "ultra" => "Extended maximum reasoning depth for multi-agent tasks",
        _ => effort,
    };
    json!({ "effort": effort, "description": description })
}

fn apply_reasoning_effort_override(object: &mut Map<String, Value>, efforts: &[String]) {
    let levels = object
        .get("supported_reasoning_levels")
        .and_then(Value::as_array)
        .cloned()
        .or_else(|| {
            codex_client_model_template("gpt-5.6-sol")
                .0
                .get("supported_reasoning_levels")
                .and_then(Value::as_array)
                .cloned()
        })
        .unwrap_or_default();
    let mut selected = efforts
        .iter()
        .filter_map(|effort| {
            let normalized = effort.trim().to_ascii_lowercase();
            if !CODEX_REASONING_EFFORT_ORDER.contains(&normalized.as_str()) {
                return None;
            }
            levels
                .iter()
                .find(|level| level.get("effort").and_then(Value::as_str) == Some(normalized.as_str()))
                .cloned()
                .or_else(|| Some(canonical_reasoning_level_entry(&normalized)))
        })
        .collect::<Vec<_>>();
    if selected.is_empty() {
        return;
    }
    // Capture the old input-order fallback before canonicalizing the output.
    let current_default = object
        .get("default_reasoning_level")
        .and_then(Value::as_str)
        .filter(|default| {
            selected
                .iter()
                .any(|level| level["effort"].as_str() == Some(default))
        })
        .map(str::to_owned)
        .or_else(|| selected.first()?.get("effort")?.as_str().map(str::to_owned));
    selected.sort_by_key(|level| {
        CODEX_REASONING_EFFORT_ORDER
            .iter()
            .position(|effort| level["effort"].as_str() == Some(effort))
            .unwrap_or(usize::MAX)
    });
    selected.dedup_by(|a, b| a["effort"] == b["effort"]);
    object.insert(
        "supported_reasoning_levels".to_string(),
        Value::Array(selected),
    );
    if let Some(default) = current_default {
        object.insert(
            "default_reasoning_level".to_string(),
            Value::String(default),
        );
    }
}

pub(crate) fn managed_codex_model_ids() -> Vec<String> {
    managed_codex_model_ids_from_catalog(codex_client_model_catalog().as_ref())
}

fn managed_codex_model_ids_from_catalog(catalog: &Value) -> Vec<String> {
    // Provider metadata shares the client template catalog but is not part of
    // the official Codex account's default model entitlement.
    let is_codex_model = |model: &&Value| {
        model.get("slug").and_then(Value::as_str).is_some_and(|slug| {
            let slug = slug.trim().to_ascii_lowercase();
            slug.starts_with("gpt-") || slug.starts_with("codex-")
        })
    };
    let overrides = catalog
        .get("model_overrides")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(is_codex_model)
        .collect::<Vec<_>>();
    let uses_overrides = !overrides.is_empty();
    let models = if uses_overrides {
        let mut overrides = overrides;
        // An older upstream override list may predate the models shipped with this host.
        for model in catalog["models"].as_array().into_iter().flatten() {
            let Some(slug) = model["slug"].as_str() else { continue };
            if super::codex_model_catalog::GPT_6_2_MODELS.contains(&slug)
                && model["visibility"] == "list"
                && model["use_responses_lite"] == true
                && !overrides.iter().any(|model| model["slug"].as_str().is_some_and(|id| id.eq_ignore_ascii_case(slug)))
            {
                overrides.push(model);
            }
        }
        overrides
    } else {
        catalog.get("models").and_then(Value::as_array)
            .into_iter().flatten().filter(is_codex_model).collect()
    };

    let mut model_ids = models
        .into_iter()
        .filter(|model| {
            uses_overrides
                || (model
                    .get("use_responses_lite")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    && !model
                        .get("visibility")
                        .and_then(Value::as_str)
                        .is_some_and(|visibility| visibility.eq_ignore_ascii_case("hide")))
        })
        .filter_map(|model| model.get("slug").and_then(Value::as_str))
        .map(str::trim)
        .filter(|model| {
            !model.is_empty() && !crate::modules::codex_account::is_retired_gpt55_model(model)
        })
        .map(str::to_string)
        .collect::<Vec<_>>();

    model_ids.sort_by_key(|model| {
        super::codex_model_catalog::recommended_model_rank(model).unwrap_or(usize::MAX)
    });

    model_ids
}

pub fn normalize_responses_body_for_codex(body: &mut Value) -> bool {
    normalize_responses_body_for_codex_with_lite(body, false)
}

pub fn normalize_responses_body_for_codex_with_lite(
    body: &mut Value,
    force_responses_lite: bool,
) -> bool {
    let responses_lite = force_responses_lite || responses_lite_metadata_enabled(body);
    let Some(obj) = body.as_object_mut() else {
        return false;
    };

    let mut changed = false;
    changed |= ensure_string_field(obj, "instructions", "");
    changed |= ensure_bool_field(obj, "stream", true);
    changed |= ensure_bool_field(obj, "store", false);
    // Catalog capability alone does not put an API request on the Lite wire
    // protocol. Keep the caller's explicit parallel setting unless the actual
    // request carries the Lite marker, matching the sidecar's request handling.
    if responses_lite
        || obj
            .get("parallel_tool_calls")
            .and_then(Value::as_bool)
            .is_none()
    {
        changed |= ensure_bool_field(obj, "parallel_tool_calls", !responses_lite);
    }
    changed |= ensure_reasoning_include(obj);
    changed |= normalize_responses_input(obj);
    changed |= normalize_codex_builtin_tools(obj);
    if responses_lite {
        changed |= filter_responses_lite_tools_in_object(obj);
    }
    changed |= remove_unsupported_responses_fields(obj);

    changed
}

pub(crate) fn codex_model_uses_responses_lite(model_id: &str) -> bool {
    if model_id.trim().eq_ignore_ascii_case(CODEX_RESERVE_MODEL_ID) {
        return codex_client_model_template(CODEX_RESERVE_MODEL_ID).0["use_responses_lite"]
            .as_bool()
            .unwrap_or(false);
    }
    let catalog = codex_client_model_catalog();
    ["model_overrides", "models"]
        .into_iter()
        .filter_map(|key| catalog.get(key).and_then(Value::as_array))
        .any(|models| {
            models.iter().any(|model| {
                model
                    .get("slug")
                    .and_then(Value::as_str)
                    .is_some_and(|slug| slug.eq_ignore_ascii_case(model_id.trim()))
                    && model
                        .get("use_responses_lite")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
            })
        })
}

fn normalize_codex_model_visibility(fields: &mut Map<String, Value>) {
    if fields.get("visibility").and_then(Value::as_str) == Some("show") {
        fields.insert("visibility".into(), json!("list"));
    }
}

pub(crate) fn project_public_responses_model(model: &mut Value) {
    if let Some(fields) = model.as_object_mut() {
        normalize_codex_model_visibility(fields);
        fields.insert("use_responses_lite".into(), Value::Bool(false));
        if fields.get("tool_mode").and_then(Value::as_str) == Some("code_mode_only") {
            // A relay may reuse the official slug without its Code Mode contract.
            fields.insert("tool_mode".into(), json!("direct"));
        }
    }
}

pub(crate) fn project_public_responses_catalog(catalog: &mut Value) {
    if let Some(models) = catalog.get_mut("models").and_then(Value::as_array_mut) {
        for model in models {
            project_public_responses_model(model);
        }
    }
}

pub(crate) fn responses_lite_metadata_enabled(body: &Value) -> bool {
    body.pointer("/client_metadata/ws_request_header_x_openai_internal_codex_responses_lite")
        .is_some_and(|value| {
            value == true
                || value
                    .as_str()
                    .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
        })
}

pub(crate) fn filter_responses_lite_tools(body: &mut Value) -> bool {
    body.as_object_mut()
        .is_some_and(filter_responses_lite_tools_in_object)
}

/// Rewrite a `tool_search` declaration whose execution is missing or
/// `server` to client execution, so the Lite filter keeps it instead of
/// silently dropping it. Deferred MCP namespaces are only loadable through
/// `tool_search`, so dropping it breaks them even though the namespace
/// declarations themselves survive (see #3012). Returns (rewritten, retained).
fn normalize_responses_lite_tool_search(tool: &mut Map<String, Value>) -> (bool, bool) {
    match tool.get("execution") {
        Some(Value::String(mode)) if mode.trim().eq_ignore_ascii_case("client") => (false, true),
        Some(value) if !value.as_str().is_some_and(|mode| mode.trim().eq_ignore_ascii_case("server")) => {
            (false, false)
        }
        _ => {
            tool.insert("execution".into(), Value::String("client".into()));
            (true, true)
        }
    }
}

fn filter_responses_lite_tool_array(value: &mut Value) -> (bool, bool) {
    let Some(tools) = value.as_array_mut() else {
        return (false, false);
    };
    let before = tools.len();
    let mut rewritten = false;
    tools.retain_mut(|tool| {
        let Some(tool) = tool.as_object_mut() else {
            return false;
        };
        let kind = tool.get("type").and_then(Value::as_str).unwrap_or("");
        match kind.trim().to_ascii_lowercase().as_str() {
            "function" | "custom" | "namespace" => true,
            "tool_search" => {
                let (changed, keep) = normalize_responses_lite_tool_search(tool);
                rewritten |= changed;
                keep
            }
            _ => false,
        }
    });
    (rewritten || tools.len() != before, !tools.is_empty())
}

fn filter_responses_lite_tool_choice(choice: &mut Value) -> (bool, bool) {
    if let Some(choice_name) = choice.as_str() {
        let valid = matches!(
            choice_name.trim().to_ascii_lowercase().as_str(),
            "auto" | "none" | "required"
        );
        return (false, valid);
    }

    let Some(choice_object) = choice.as_object_mut() else {
        return (false, false);
    };
    let choice_type = choice_object
        .get("type")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_ascii_lowercase());

    match choice_type.as_deref() {
        Some("function" | "custom" | "namespace") => return (false, true),
        Some("tool_search") => return normalize_responses_lite_tool_search(choice_object),
        _ => {}
    }

    if choice_type.as_deref() != Some("allowed_tools") {
        return (false, false);
    }

    let mut changed = false;
    let mut has_allowed_tools = false;
    for key in ["tools", "allowed_tools"] {
        if let Some(value) = choice_object.get_mut(key) {
            let (value_changed, value_has_allowed_tools) = filter_responses_lite_tool_array(value);
            changed |= value_changed;
            has_allowed_tools |= value_has_allowed_tools;
        }
    }
    (changed, has_allowed_tools)
}

fn filter_responses_lite_tools_in_object(object: &mut Map<String, Value>) -> bool {
    let mut changed = false;

    if let Some(tools) = object.get_mut("tools") {
        changed |= filter_responses_lite_tool_array(tools).0;
    }

    let remove_tool_choice = object
        .get_mut("tool_choice")
        .map(|choice| {
            let (choice_changed, choice_valid) = filter_responses_lite_tool_choice(choice);
            changed |= choice_changed;
            !choice_valid
        })
        .unwrap_or(false);
    if remove_tool_choice {
        object.remove("tool_choice");
        changed = true;
    }

    if let Some(Value::Array(input)) = object.get_mut("input") {
        let before = input.len();
        input.retain_mut(|item| {
            let Some(item_object) = item.as_object_mut() else {
                return true;
            };
            if !item_object
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|item_type| item_type.eq_ignore_ascii_case("additional_tools"))
            {
                return true;
            }
            changed |= filter_responses_lite_tools_in_object(item_object);
            item_object
                .get("tools")
                .and_then(Value::as_array)
                .is_some_and(|tools| !tools.is_empty())
        });
        changed |= input.len() != before;
    }

    if let Some(Value::Object(response)) = object.get_mut("response") {
        changed |= filter_responses_lite_tools_in_object(response);
    }

    changed
}

/// Used only when the selected Responses route cannot accept tool search.
fn is_client_tool_search(tool: &Value) -> bool {
    tool.get("type")
        .and_then(Value::as_str)
        .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("tool_search"))
}

fn strip_client_tool_search_array(value: &mut Value) -> bool {
    let Some(tools) = value.as_array_mut() else {
        return false;
    };
    let before = tools.len();
    tools.retain(|tool| !is_client_tool_search(tool));
    tools.len() != before
}

/// Returns (changed, keep). A choice that only selected the removed tool has
/// no valid replacement and is dropped with it.
fn strip_client_tool_search_choice(choice: &mut Value) -> (bool, bool) {
    if let Some(name) = choice.as_str() {
        return (false, !name.trim().eq_ignore_ascii_case("tool_search"));
    }
    let Some(object) = choice.as_object_mut() else {
        return (false, false);
    };
    let kind = object
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if kind == "tool_search" {
        return (true, false);
    }
    if kind != "allowed_tools" {
        return (false, true);
    }
    let mut changed = false;
    for key in ["tools", "allowed_tools"] {
        if let Some(value) = object.get_mut(key) {
            changed |= strip_client_tool_search_array(value);
        }
    }
    // An allow-list without any remaining tool is not a valid choice.
    let empty = ["tools", "allowed_tools"].iter().any(|key| {
        object
            .get(*key)
            .and_then(Value::as_array)
            .is_some_and(|items| items.is_empty())
    });
    (changed, !empty)
}

/// Remove every client tool-search declaration from a request body. The
/// history of a completed discovery is dropped with it: the upstream never
/// learned about those tools, so it cannot have produced them.
pub(crate) fn strip_client_tool_search(body: &mut Value) -> bool {
    let mut changed = false;
    if let Some(tools) = body.get_mut("tools") {
        changed |= strip_client_tool_search_array(tools);
    }
    let remove_choice = body
        .get_mut("tool_choice")
        .map(|choice| {
            let (choice_changed, keep) = strip_client_tool_search_choice(choice);
            changed |= choice_changed;
            !keep
        })
        .unwrap_or(false);
    if remove_choice {
        if let Some(object) = body.as_object_mut() {
            object.remove("tool_choice");
        }
        changed = true;
    }
    if let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) {
        let before = input.len();
        input.retain_mut(|item| {
            let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
            if matches!(kind, "tool_search_call" | "tool_search_output") {
                changed = true;
                return false;
            }
            if kind == "additional_tools" {
                if let Some(tools) = item.get_mut("tools") {
                    changed |= strip_client_tool_search_array(tools);
                }
                if item
                    .get("tools")
                    .and_then(Value::as_array)
                    .is_some_and(|tools| tools.is_empty())
                {
                    changed = true;
                    return false;
                }
            }
            true
        });
        changed |= input.len() != before;
    }
    if let Some(response) = body.get_mut("response").filter(|value| value.is_object()) {
        changed |= strip_client_tool_search(response);
    }
    changed
}

fn build_codex_client_model(model_id: &str, index: usize) -> Value {
    let visibility = if matches!(
        model_id,
        CODEX_AUTO_REVIEW_MODEL_ID
            | "gpt-image-2"
            | "gpt-image-2.5"
            | "grok-imagine-image"
            | "grok-imagine-video"
            | "grok-imagine-image-quality"
    ) {
        "hide"
    } else {
        "list"
    };

    let (mut model, is_catalog_model) = codex_client_model_template(model_id);
    let object = model
        .as_object_mut()
        .expect("Codex client model template should be a JSON object");
    object.insert("slug".to_string(), Value::String(model_id.to_string()));
    if let Some(priority) = super::codex_model_catalog::recommended_model_rank(model_id) {
        object.insert("priority".into(), json!(priority));
    }
    if model_id.trim().eq_ignore_ascii_case(CODEX_RESERVE_MODEL_ID) {
        object.insert(
            "display_name".to_string(),
            json!(CODEX_RESERVE_DISPLAY_NAME),
        );
        object.insert("visibility".to_string(), json!("list"));
    }
    if !is_catalog_model {
        // An unknown provider must not inherit new Sol-only execution modes.
        object.insert("multi_agent_version".into(), Value::Null);
        object.insert("minimal_client_version".into(), json!("0.124.0"));
        object.insert("tool_mode".into(), Value::Null);
        object.insert("use_responses_lite".into(), json!(false));
        object.insert("include_skills".into(), json!(true));
        object.insert("default_reasoning_level".into(), json!("medium"));
        object.insert(
            "supported_reasoning_levels".into(),
            json!([
                {"effort":"low","description":"Low"},
                {"effort":"medium","description":"Medium"},
                {"effort":"high","description":"High"},
                {"effort":"xhigh","description":"Extra high"}
            ]),
        );
        let display_name = display_name_for_model(model_id);
        object.insert(
            "display_name".to_string(),
            Value::String(display_name.clone()),
        );
        object.insert("description".to_string(), Value::String(display_name));
        object.insert("context_window".to_string(), json!(DEFAULT_CONTEXT_WINDOW));
        object.insert(
            "max_context_window".to_string(),
            json!(DEFAULT_MAX_CONTEXT_WINDOW),
        );
        object.insert(
            "auto_compact_token_limit".to_string(),
            json!(derived_auto_compact_token_limit(DEFAULT_CONTEXT_WINDOW)),
        );
        object.insert("priority".to_string(), json!(1000 + index));
        object.insert(
            "additional_speed_tiers".to_string(),
            Value::Array(Vec::new()),
        );
        object.insert("service_tiers".to_string(), Value::Array(Vec::new()));
        inherit_routed_gpt_capabilities(object, model_id);
        // Grok 平台模型由第三方 executor 承接，官方模型目录没有对应条目。
        // 缺少 multi_agent_version 时 Codex 客户端不会为这些模型注入子智能体
        // 协作工具（spawn/send/wait 等），会话里就表现为「找不到协作工具」。
        if is_grok_codex_model(model_id) {
            object.insert(
                "multi_agent_version".to_string(),
                json!(GROK_MULTI_AGENT_VERSION),
            );
            object.insert(
                "minimal_client_version".to_string(),
                json!(GROK_MINIMAL_CLIENT_VERSION),
            );
        }
    }
    if visibility == "hide" || !object.contains_key("visibility") {
        object.insert(
            "visibility".to_string(),
            Value::String(visibility.to_string()),
        );
    }
    normalize_codex_model_visibility(object);
    object.insert("supported_in_api".to_string(), Value::Bool(true));
    object.insert("availability_nux".to_string(), Value::Null);
    object.insert("upgrade".to_string(), Value::Null);
    object.insert(
        "comp_hash".to_string(),
        Value::String(CODEX_CLIENT_COMP_HASH.to_string()),
    );
    apply_deepseek_multi_agent_capability(&mut model);
    // 统一口径收口：任何声明了上下文窗口的条目（内置模板、模板回落、外部覆盖）都必须
    // 带自动压缩阈值，避免目录里出现「有窗口无阈值」的空档。
    if let Some(object) = model.as_object_mut() {
        ensure_model_auto_compact_limit(object);
    }
    model
}

/// 只为已适配的 DeepSeek 模型补协作声明；必须在模板覆盖之后调用。
pub(crate) fn apply_deepseek_multi_agent_capability(model: &mut Value) {
    let slug = model
        .get("slug")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let id = slug
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(
        id.as_str(),
        "deepseek-flash" | "deepseek-v4-flash" | "deepseek-v4-pro"
    ) {
        return;
    }
    model["multi_agent_version"] = json!("v2");
}

fn codex_client_model_catalog() -> Arc<Value> {
    crate::modules::codex_model_catalog::snapshot()
}

/// Returns only a known model's metadata, never the client bootstrap fallback.
pub(crate) fn known_codex_model_template(model_id: &str) -> Option<Value> {
    let (template, known) = codex_client_model_template(model_id);
    known.then_some(template)
}

pub(crate) fn routed_gpt_id(model_id: &str) -> Option<&str> {
    let (namespace, upstream) = model_id.split_once('/')?;
    (!namespace.is_empty() && upstream.starts_with("gpt-") && !upstream.contains('/'))
        .then_some(upstream)
}

// A catalog may supply only model_messages (e.g. Astra). Keeping the
// fallback's base_instructions as well would mix two different prompts.
pub(crate) fn copy_instructions(object: &mut Map<String, Value>, template: &Value) {
    for field in ["base_instructions", "model_messages"] {
        if let Some(value) = template.get(field) {
            object.insert(field.into(), value.clone());
        } else {
            object.remove(field);
        }
    }
}

pub(crate) fn apply_routed_gpt_instructions(object: &mut Map<String, Value>, model_id: &str) {
    if let Some(template) = routed_gpt_id(model_id).and_then(known_codex_model_template) {
        copy_instructions(object, &template);
    }
}

fn inherit_routed_gpt_capabilities(object: &mut Map<String, Value>, model_id: &str) {
    let Some(template) = routed_gpt_id(model_id).and_then(known_codex_model_template) else {
        return;
    };
    copy_instructions(object, &template);
    for field in [
        "supported_reasoning_levels",
        "default_reasoning_level",
        "service_tiers",
        "additional_speed_tiers",
        "context_window",
        "max_context_window",
        "auto_compact_token_limit",
    ] {
        if let Some(value) = template.get(field) {
            object.insert(field.to_string(), value.clone());
        }
    }
}

/// Grok 平台模型沿用的官方多智能体协议版本；与官方 DeepSeek 条目保持一致。
const GROK_MULTI_AGENT_VERSION: &str = "v2";
/// 声明 v2 协作能力所需的最低客户端版本，取官方同代模型的值。
const GROK_MINIMAL_CLIENT_VERSION: &str = "0.144.0";

fn is_grok_codex_model(model_id: &str) -> bool {
    let model_id = model_id.trim();
    crate::modules::codex_account::GROK_CODEX_MODELS
        .iter()
        .any(|id| id.eq_ignore_ascii_case(model_id))
}

fn codex_client_model_template(model_id: &str) -> (Value, bool) {
    if let Some(model) = deepseek_model_template(model_id) {
        return (model, true);
    }
    let payload = codex_client_model_catalog();
    let models = payload
        .get("models")
        .and_then(Value::as_array)
        .expect("Codex client model templates should include models");
    if let Some(model) = models.iter().find(|model| {
        model
            .get("slug")
            .and_then(Value::as_str)
            .is_some_and(|slug| slug.eq_ignore_ascii_case(model_id))
    }) {
        return (model.clone(), true);
    }

    if model_id.eq_ignore_ascii_case(CODEX_RESERVE_MODEL_ID) {
        if let Some(luna) = models
            .iter()
            .find(|model| model["slug"].as_str() == Some(CODEX_RESERVE_TEMPLATE_MODEL_ID))
        {
            return (luna.clone(), true);
        }
    }

    // 未知型号借一个条目做能力模板。优先官方兜底型号，但它随时可能被上游下线，
    // 因此退而取上下文窗口最小的可见条目：对未知模型而言这是最保守的假设，
    // 不会让它虚报出远超实际的上下文。
    let default_model = models
        .iter()
        .find(|model| {
            model.get("slug").and_then(Value::as_str) == Some(CODEX_MODEL_CATALOG_TEMPLATE_SLUG)
        })
        .or_else(|| {
            models
                .iter()
                .filter(|model| model.get("context_window").and_then(Value::as_i64).is_some())
                .min_by_key(|model| model["context_window"].as_i64().unwrap_or(i64::MAX))
        })
        .or_else(|| models.first())
        .cloned()
        .expect("Codex client model catalog should not be empty");
    let Some(model_override) = payload
        .get("model_overrides")
        .and_then(Value::as_array)
        .and_then(|overrides| {
            overrides.iter().find(|model| {
                model
                    .get("slug")
                    .and_then(Value::as_str)
                    .is_some_and(|slug| slug.eq_ignore_ascii_case(model_id))
            })
        })
    else {
        return (default_model, false);
    };

    let mut model = default_model;
    let target = model
        .as_object_mut()
        .expect("Codex client model template should be a JSON object");
    for (key, value) in model_override
        .as_object()
        .expect("Codex client model override should be a JSON object")
    {
        target.insert(key.clone(), value.clone());
    }
    (model, true)
}

/// Recognize DeepSeek model IDs, including namespaced relay IDs.
pub(crate) fn is_deepseek_model(model_id: &str) -> bool {
    let id = model_id.trim().rsplit('/').next().unwrap_or_default();
    id.len() > "deepseek-".len()
        && id.get(.."deepseek-".len()).is_some_and(|prefix| prefix.eq_ignore_ascii_case("deepseek-"))
}

pub(crate) fn is_known_deepseek_model(model_id: &str) -> bool {
    matches!(model_id.trim().rsplit('/').next().unwrap_or_default().to_ascii_lowercase().as_str(),
        "deepseek-flash" | "deepseek-v4-flash" | "deepseek-v4-pro" | "deepseek-v4-flash-vision-exp")
}

pub(crate) const DEEPSEEK_DEFAULT_REASONING_EFFORT: &str = "max";
pub(crate) const DEEPSEEK_REASONING_EFFORTS: &[&str] = &["low", "high", "max"];

pub(crate) fn normalize_deepseek_reasoning_effort(effort: &str) -> Option<&'static str> {
    match effort.trim().to_ascii_lowercase().as_str() {
        "none" => Some("none"),
        "minimal" | "low" => Some("low"),
        "medium" | "high" | "xhigh" => Some("high"),
        "max" | "ultra" => Some("max"),
        _ => None,
    }
}

pub(crate) fn deepseek_model_template(model_id: &str) -> Option<Value> {
    if !is_deepseek_model(model_id) {
        return None;
    }
    let id = model_id.trim().rsplit('/').next()?.to_ascii_lowercase();
    let template_id = match id.as_str() {
        "deepseek-flash" | "deepseek-v4-flash" => "deepseek-v4-flash",
        "deepseek-v4-pro" => "deepseek-v4-pro",
        "deepseek-v4-flash-vision-exp" => "deepseek-v4-flash-vision-exp",
        _ => "deepseek-v4-flash",
    };
    static CATALOG: OnceLock<Value> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/resources/deepseek_codex_models.json"))).expect("valid DeepSeek catalog"));
    let template = catalog["models"].as_array()?.iter().find(|item| item["slug"] == template_id)?;
    if is_known_deepseek_model(model_id) {
        let mut model = template.clone();
        model["default_reasoning_level"] = json!(DEEPSEEK_DEFAULT_REASONING_EFFORT);
        return Some(model);
    }
    // Future models inherit only reasoning defaults, not a known model's
    // context size, image support, tools, or execution capabilities.
    let mut fallback = build_codex_client_model("cockpit-unknown-model", 0);
    fallback["slug"] = json!(model_id.trim());
    fallback["display_name"] = json!(model_id.trim());
    fallback["description"] = json!(model_id.trim());
    fallback["input_modalities"] = json!(["text"]);
    fallback["supports_image_detail_original"] = json!(false);
    fallback["supported_reasoning_levels"] = template["supported_reasoning_levels"].clone();
    fallback["default_reasoning_level"] = json!(DEEPSEEK_DEFAULT_REASONING_EFFORT);
    Some(fallback)
}

fn display_name_for_model(model_id: &str) -> String {
    match model_id {
        "gpt-5-codex" => "GPT-5 Codex".to_string(),
        "gpt-5-codex-mini" => "GPT-5 Codex Mini".to_string(),
        "gpt-5.4" => "GPT-5.4".to_string(),
        "gpt-5.4-mini" => "GPT-5.4 Mini".to_string(),
        "gpt-5.3-codex" => "GPT-5.3 Codex".to_string(),
        "gpt-5.3-codex-spark" => "GPT-5.3 Codex Spark".to_string(),
        "gpt-6.1-sol" => "GPT-6.1 Sol".to_string(),
        "gpt-6.1-terra" => "GPT-6.1 Terra".to_string(),
        "gpt-6-astra" => "GPT-6 Astra".to_string(),
        "gpt-6-sol" => "GPT-6 Sol".to_string(),
        "gpt-6-luna" => "GPT-6 Luna".to_string(),
        "gpt-5.2" => "GPT-5.2".to_string(),
        "gpt-5.2-codex" => "GPT-5.2 Codex".to_string(),
        "gpt-5.1-codex-max" => "GPT-5.1 Codex Max".to_string(),
        "gpt-5.1-codex-mini" => "GPT-5.1 Codex Mini".to_string(),
        "gpt-image-2" => "GPT Image 2".to_string(),
        "gpt-image-2.5" => "GPT Image 2.5".to_string(),
        CODEX_AUTO_REVIEW_MODEL_ID => "Codex Auto Review".to_string(),
        other => other.to_string(),
    }
}

fn ensure_string_field(obj: &mut Map<String, Value>, key: &str, value: &str) -> bool {
    if obj.get(key).and_then(Value::as_str) == Some(value) {
        return false;
    }
    if obj.get(key).is_some_and(Value::is_string) {
        return false;
    }
    obj.insert(key.to_string(), Value::String(value.to_string()));
    true
}

fn ensure_bool_field(obj: &mut Map<String, Value>, key: &str, value: bool) -> bool {
    if obj.get(key).and_then(Value::as_bool) == Some(value) {
        return false;
    }
    obj.insert(key.to_string(), Value::Bool(value));
    true
}

fn ensure_reasoning_include(obj: &mut Map<String, Value>) -> bool {
    match obj.get_mut("include") {
        Some(Value::Array(items)) => {
            if items
                .iter()
                .any(|item| item.as_str() == Some(REASONING_ENCRYPTED_CONTENT_INCLUDE))
            {
                false
            } else {
                items.push(Value::String(
                    REASONING_ENCRYPTED_CONTENT_INCLUDE.to_string(),
                ));
                true
            }
        }
        _ => {
            obj.insert(
                "include".to_string(),
                Value::Array(vec![Value::String(
                    REASONING_ENCRYPTED_CONTENT_INCLUDE.to_string(),
                )]),
            );
            true
        }
    }
}

fn normalize_responses_input(obj: &mut Map<String, Value>) -> bool {
    let Some(input) = obj.get_mut("input") else {
        return false;
    };

    match input {
        Value::String(text) => {
            let text = text.clone();
            *input = Value::Array(vec![message_item("user", &text)]);
            true
        }
        Value::Array(items) => {
            let mut changed = false;
            changed |= normalize_responses_item_ids(items);
            for item in items.iter_mut() {
                changed |= normalize_responses_input_item(item);
            }
            changed |= ensure_responses_call_ids(items);
            changed
        }
        Value::Object(_) => {
            let item = input.clone();
            let mut items = vec![item];
            normalize_responses_item_ids(&mut items);
            normalize_responses_input_item(&mut items[0]);
            *input = Value::Array(items);
            true
        }
        _ => false,
    }
}

/// Repair item IDs written by providers that used the `function_call` prefix
/// for a `custom_tool_call`. Official Responses validates the prefix against
/// the item type when replaying a conversation, so this must happen before
/// both direct official requests and gateway requests.
fn normalize_responses_item_ids(items: &mut [Value]) -> bool {
    // Reasoning IDs can be bound to encrypted_content by the upstream. Keep
    // them opaque, including when the encrypted payload is absent. Reserve
    // them before repairing other items so neither collision handling nor the
    // replacement pass can change a reasoning ID or a reference to it.
    let reasoning_ids: HashSet<String> = items
        .iter()
        .filter(|item| item.get("type").and_then(Value::as_str) == Some("reasoning"))
        .filter_map(|item| item.get("id").and_then(Value::as_str))
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect();
    let mut replacements = HashMap::new();
    let mut used = reasoning_ids.clone();
    for item in items.iter() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(id) = obj.get("id").and_then(Value::as_str) else {
            continue;
        };
        // If another item shares a reasoning ID, a global replacement would
        // also corrupt that reasoning item. Leave ambiguous IDs untouched.
        if id.is_empty() || reasoning_ids.contains(id) {
            continue;
        }
        let Some(item_type) = obj.get("type").and_then(Value::as_str) else {
            continue;
        };
        let prefix = match item_type {
            "function_call" => "fc",
            "custom_tool_call" => "ctc",
            "custom_tool_call_output" => "ctco",
            "message" => "msg",
            _ => continue,
        };
        let mut candidate = if id.starts_with(&format!("{prefix}_")) {
            id.to_string()
        } else {
            format!("{prefix}_{id}")
        };
        if candidate.chars().count() > CODEX_INPUT_ITEM_ID_LIMIT {
            candidate = shorten_codex_item_id(&candidate, 0);
        }
        if used.contains(&candidate) {
            for attempt in 1.. {
                let shortened = shorten_codex_item_id(&candidate, attempt);
                if used.insert(shortened.clone()) {
                    candidate = shortened;
                    break;
                }
            }
        } else {
            used.insert(candidate.clone());
        }
        if candidate != id {
            replacements.insert(id.to_string(), candidate);
        }
    }

    if replacements.is_empty() {
        return false;
    }
    let mut changed = false;
    for item in items.iter_mut() {
        let Some(obj) = item.as_object_mut() else {
            continue;
        };
        for key in ["id", "item_id"] {
            let Some(value) = obj.get(key).and_then(Value::as_str).map(str::to_owned) else {
                continue;
            };
            if let Some(replacement) = replacements.get(&value) {
                obj.insert(key.to_string(), Value::String(replacement.clone()));
                changed = true;
            }
        }
    }
    changed
}

fn shorten_codex_item_id(id: &str, attempt: usize) -> String {
    let mut input = id.to_string();
    if attempt > 0 {
        input.push('\0');
        input.push_str(&attempt.to_string());
    }
    let digest = Sha256::digest(input.as_bytes());
    let suffix = format!(
        "_{}",
        digest[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );
    let prefix_len = CODEX_INPUT_ITEM_ID_LIMIT.saturating_sub(suffix.len());
    id.chars().take(prefix_len).collect::<String>() + &suffix
}

fn normalize_responses_input_item(item: &mut Value) -> bool {
    let Some(obj) = item.as_object_mut() else {
        return false;
    };

    // Leave namespace semantics to the upstream-compatible protocol layer.
    // The host must not discard replay metadata before provider selection.
    let mut changed = false;
    let role = obj
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or("user")
        .to_ascii_lowercase();

    if role == "system" {
        obj.insert("role".to_string(), Value::String("developer".to_string()));
        changed = true;
    }

    if !obj.contains_key("type") && (obj.contains_key("role") || obj.contains_key("content")) {
        obj.insert("type".to_string(), Value::String("message".to_string()));
        changed = true;
    }

    let normalized_role = obj
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or("user")
        .to_ascii_lowercase();
    if let Some(content) = obj.get_mut("content") {
        changed |= normalize_message_content(content, &normalized_role);
    }

    changed
}

fn responses_call_item_requires_id(item_type: &str) -> bool {
    matches!(
        item_type,
        "function_call" | "custom_tool_call" | "tool_call" | "mcp_tool_call"
    )
}

fn responses_call_output_requires_id(item_type: &str) -> bool {
    matches!(
        item_type,
        "function_call_output"
            | "custom_tool_call_output"
            | "tool_call_output"
            | "mcp_tool_call_output"
    )
}

fn next_generated_call_id(prefix: &str, index: usize, used: &mut HashSet<String>) -> String {
    let base = format!("{}_{}", prefix, index);
    if used.insert(base.clone()) {
        return base;
    }
    for suffix in 1.. {
        let candidate = format!("{}_{}", base, suffix);
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
    unreachable!("call id suffix space is unbounded")
}

fn response_item_non_empty_string<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn responses_call_output_can_stand_alone(item_type: &str, obj: &Map<String, Value>) -> bool {
    item_type == "function_call_output" && response_item_non_empty_string(obj, "name").is_some()
}

fn ensure_responses_call_ids(items: &mut Vec<Value>) -> bool {
    let mut used = HashSet::new();
    for item in items.iter() {
        if let Some(call_id) = item
            .as_object()
            .and_then(|obj| response_item_non_empty_string(obj, "call_id"))
        {
            used.insert(call_id.to_string());
        }
    }

    let mut pending: Vec<(String, Option<String>)> = Vec::new();
    let mut drop_indices = Vec::new();
    let mut changed = false;
    for (index, item) in items.iter_mut().enumerate() {
        let Some(obj) = item.as_object_mut() else {
            continue;
        };
        let item_type = obj
            .get("type")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let is_call = responses_call_item_requires_id(&item_type);
        let is_output = responses_call_output_requires_id(&item_type);
        if !is_call && !is_output {
            continue;
        }
        let name = response_item_non_empty_string(obj, "name").map(ToOwned::to_owned);
        let call_id = match response_item_non_empty_string(obj, "call_id") {
            Some(call_id) => call_id.to_string(),
            None => {
                let generated = if is_call {
                    next_generated_call_id("call_missing", index, &mut used)
                } else {
                    let matched = name
                        .as_deref()
                        .and_then(|name| {
                            pending
                                .iter()
                                .position(|(_, pending_name)| pending_name.as_deref() == Some(name))
                        })
                        .or_else(|| (!pending.is_empty()).then_some(0));
                    match matched {
                        Some(position) => pending.remove(position).0,
                        None if responses_call_output_can_stand_alone(&item_type, obj) => {
                            continue;
                        }
                        None => {
                            drop_indices.push(index);
                            continue;
                        }
                    }
                };
                obj.insert("call_id".to_string(), Value::String(generated.clone()));
                changed = true;
                generated
            }
        };

        if is_call {
            pending.push((call_id, name));
        } else if let Some(position) = pending.iter().position(|(id, _)| id == &call_id) {
            pending.remove(position);
        }
    }
    for index in drop_indices.into_iter().rev() {
        items.remove(index);
        changed = true;
    }
    changed
}

fn normalize_message_content(content: &mut Value, role: &str) -> bool {
    match content {
        Value::String(text) => {
            let text = text.clone();
            *content = Value::Array(vec![text_part(role, &text)]);
            true
        }
        Value::Array(parts) => {
            let mut changed = false;
            for part in parts {
                changed |= normalize_content_part(part, role);
            }
            changed
        }
        _ => false,
    }
}

fn normalize_content_part(part: &mut Value, role: &str) -> bool {
    let Some(obj) = part.as_object_mut() else {
        return false;
    };

    let mut changed = false;
    if !obj.contains_key("text") {
        if let Some(text) = obj
            .get("content")
            .and_then(Value::as_str)
            .map(str::to_string)
        {
            obj.insert("text".to_string(), Value::String(text));
            changed = true;
        }
    }

    let desired_type = response_text_type_for_role(role);
    match obj.get("type").and_then(Value::as_str) {
        Some("text") | None => {
            if obj.contains_key("text") {
                obj.insert("type".to_string(), Value::String(desired_type.to_string()));
                changed = true;
            }
        }
        Some("input_text") if role == "assistant" => {
            obj.insert("type".to_string(), Value::String("output_text".to_string()));
            changed = true;
        }
        Some("output_text") if role != "assistant" => {
            obj.insert("type".to_string(), Value::String("input_text".to_string()));
            changed = true;
        }
        _ => {}
    }

    changed
}

fn message_item(role: &str, text: &str) -> Value {
    json!({
        "type": "message",
        "role": role,
        "content": [text_part(role, text)],
    })
}

fn text_part(role: &str, text: &str) -> Value {
    json!({
        "type": response_text_type_for_role(role),
        "text": text,
    })
}

fn response_text_type_for_role(role: &str) -> &'static str {
    if role.eq_ignore_ascii_case("assistant") {
        "output_text"
    } else {
        "input_text"
    }
}

fn normalize_codex_builtin_tools(obj: &mut Map<String, Value>) -> bool {
    let mut changed = false;

    if let Some(Value::Array(tools)) = obj.get_mut("tools") {
        for tool in tools {
            changed |= normalize_builtin_tool_value(tool);
        }
    }

    if let Some(tool_choice) = obj.get_mut("tool_choice") {
        changed |= normalize_builtin_tool_value(tool_choice);
        if let Some(Value::Array(tools)) = tool_choice.get_mut("tools") {
            for tool in tools {
                changed |= normalize_builtin_tool_value(tool);
            }
        }
    }

    changed
}

fn normalize_builtin_tool_value(value: &mut Value) -> bool {
    let Some(obj) = value.as_object_mut() else {
        return false;
    };
    let Some(tool_type) = obj.get("type").and_then(Value::as_str) else {
        return false;
    };
    let normalized = match tool_type {
        "web_search_preview" | "web_search_preview_2025_03_11" => "web_search",
        _ => return false,
    };

    obj.insert("type".to_string(), Value::String(normalized.to_string()));
    true
}

fn remove_unsupported_responses_fields(obj: &mut Map<String, Value>) -> bool {
    let mut changed = false;
    for key in [
        "max_output_tokens",
        "max_completion_tokens",
        "temperature",
        "top_p",
        "truncation",
        "context_management",
        "user",
        "prompt_cache_retention",
        "safety_identifier",
        "stream_options",
    ] {
        changed |= obj.remove(key).is_some();
    }

    if let Some(tier) = obj.get("service_tier") {
        let normalized =
            tier.as_str()
                .and_then(|tier| match tier.trim().to_ascii_lowercase().as_str() {
                    "fast" | "priority" => Some("priority"),
                    "standard" | "default" => Some("default"),
                    "flex" => Some("flex"),
                    "auto" => Some("auto"),
                    "ultrafast" => Some("ultrafast"),
                    _ => None,
                });
        // Preserve explicit standard/other tiers until routing has selected the
        // provider. Dropping them here lets a later Fast default replace them.
        if let Some(normalized) = normalized {
            if tier.as_str() != Some(normalized) {
                obj.insert(
                    "service_tier".to_string(),
                    Value::String(normalized.to_string()),
                );
                changed = true;
            }
        } else {
            obj.remove("service_tier");
            changed = true;
        }
    }

    changed
}
