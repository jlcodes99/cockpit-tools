//! Synchronous, fail-closed protocol boundary for native WorkBuddy DelegateTool.
//! This module does not launch processes, read credentials, or execute tools.
use super::contract::ServiceError;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

const MAX_BYTES: usize = 1_048_576;
// generate_acp reads at most 32 MiB. The Responses protocol carries the same
// result in output_item.done and in the completed response's output array.
const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;
const MAX_EVENT_TEXT_BYTES: usize = MAX_BYTES * 4;
pub(super) const MAX_RESPONSE_EVENTS_BYTES: usize = MAX_EVENT_TEXT_BYTES + MAX_IMAGE_BYTES * 2;
// Responses clients resend the transcript, including base64 attachments.
// Bound the transport separately from the rolling recovery transcript.
const ACP_INPUT_BYTES: usize = super::stream_recovery::MAX_CAPTURED_BODY_BYTES;
#[path = "acp_tool_directory.rs"]
mod directory;
const MAX_DEPTH: usize = 48;
const MAX_NODES: usize = 32_768;
const MAX_SCHEMA_NODES: usize = 4_096;
const MAX_STEPS: usize = 100_000;
const MAX_NAMESPACE_DESCRIPTION_BYTES: usize = 16_384;

fn invalid(message: impl Into<String>) -> ServiceError {
    ServiceError::new(400, "workbuddy_delegate_invalid", message)
}

fn tool_description<'a>(
    declaration: &'a Value,
    label: &str,
    max_bytes: usize,
) -> Result<&'a str, ServiceError> {
    let kind = match declaration.get("description") {
        None => return Ok(""),
        Some(Value::String(text)) if text.len() <= max_bytes => return Ok(text),
        Some(Value::String(text)) => {
            return Err(invalid(format!(
                "{label}.description: expected at most {max_bytes} UTF-8 bytes, got {} bytes",
                text.len()
            )));
        }
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    };
    Err(invalid(format!(
        "{label}.description: expected a string, got {kind}"
    )))
}

pub(super) const LIMIT_CODE: &str = "acp_delegate_limit";

fn limit(field: &'static str, actual: impl std::fmt::Display, maximum: impl std::fmt::Display) -> ServiceError {
    // Only static field names and counters reach logs, never prompts or tool arguments.
    let message = format!("ACP protocol limit exceeded: {field}={actual} (maximum {maximum})");
    crate::modules::logger::log_codex_api_warn(&message);
    ServiceError::new(400, LIMIT_CODE, message)
}

fn bounded(value: &Value) -> Result<(), ServiceError> {
    bounded_input(value, "tool.bytes", MAX_BYTES)
}

// Both ACP adapters accept one JSON string around the tool input object.
// Check wire limits before decoding. The original validation still checks the
// decoded envelope and tool arguments.
fn decode_delegate_input<'a>(params: &'a Value, path: &str) -> Result<Cow<'a, Value>, ServiceError> {
    let Some(encoded) = params.pointer(path).and_then(Value::as_str) else {
        return Ok(Cow::Borrowed(params));
    };
    bounded(params)?;
    let input = serde_json::from_str(encoded)
        .map_err(|_| invalid("Delegate input must be an object"))?;
    let mut normalized = params.clone();
    *normalized.pointer_mut(path).ok_or_else(|| invalid("Delegate input is missing"))? = input;
    Ok(Cow::Owned(normalized))
}

fn bounded_input(value: &Value, field: &'static str, bytes: usize) -> Result<(), ServiceError> {
    fn walk(v: &Value, depth: usize, nodes: &mut usize) -> Result<(), ServiceError> {
        *nodes += 1;
        if depth > MAX_DEPTH {
            return Err(limit("depth", depth, MAX_DEPTH));
        }
        if *nodes > MAX_NODES {
            return Err(limit("nodes", *nodes, MAX_NODES));
        }
        match v {
            Value::Array(a) => {
                for x in a {
                    walk(x, depth + 1, nodes)?;
                }
            }
            Value::Object(o) => {
                for x in o.values() {
                    walk(x, depth + 1, nodes)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    walk(value, 0, &mut 0)?;
    let actual = super::request_metrics::json_bytes(value);
    if actual > bytes {
        return Err(limit(field, actual, bytes));
    }
    Ok(())
}
fn only(o: &Map<String, Value>, allowed: &[&str]) -> Result<(), ServiceError> {
    if o.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(invalid("Unsupported protocol field"));
    }
    Ok(())
}
fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, ServiceError> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("Required text field is missing"))
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}
fn canonical(v: &Value) -> Value {
    match v {
        Value::Object(o) => {
            let sorted: BTreeMap<_, _> = o.iter().map(|(k, v)| (k.clone(), canonical(v))).collect();
            Value::Object(sorted.into_iter().collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(canonical).collect()),
        _ => v.clone(),
    }
}
fn digest(v: &Value) -> String {
    format!("{:x}", Sha256::digest(canonical(v).to_string().as_bytes()))
}

// Codex's functions.exec accepts raw source or a pragma line followed by source.
// Never treat arbitrary client grammars as unrestricted text.
pub(super) const EXEC_GRAMMAR: &str = r#"start: pragma_source | plain_source
pragma_source: PRAGMA_LINE NEWLINE SOURCE
plain_source: SOURCE

PRAGMA_LINE: /[ \t]*\/\/ @exec:[^\r\n]*/
NEWLINE: /\r?\n/
SOURCE: /[\s\S]+/"#;

fn codex_exec_grammar(grammar: &str) -> bool {
    grammar.trim().lines().map(str::trim).eq(EXEC_GRAMMAR.lines())
}

#[derive(Clone, Debug, PartialEq)]
struct Tool {
    alias: String,
    name: String,
    namespace: Option<String>,
    custom: bool,
    exec_grammar: bool,
    description: String,
    namespace_description: Option<std::sync::Arc<str>>,
    deferred: bool,
    schema: Value,
}

impl Tool {
    fn arguments<'a>(&self, input: &'a Value) -> Cow<'a, Value> {
        let properties = &self.schema["properties"];
        let mut args = Cow::Borrowed(input);
        // Codex uses a yield interval for interactive command sessions.
        if self.name == "exec_command" && self.namespace.is_none()
            && properties.get("yield_time_ms").is_some() && properties.get("timeout_ms").is_none()
            && input.get("timeout_ms").is_some()
        {
            if let Some(args) = args.to_mut().as_object_mut() {
                if let Some(timeout) = args.remove("timeout_ms") {
                    args.entry("yield_time_ms").or_insert(timeout);
                }
            }
        }
        // DelegateTool sometimes quotes integer fields. Normalize before BOTH
        // approval and dispatch, and only for exact decimal round trips. The
        // complete schema (including bounds and enum) is still checked below.
        if !self.custom {
            for (key, field) in properties.as_object().into_iter().flatten() {
                if field["type"] != "integer" { continue; }
                let Some(raw) = args.get(key).and_then(Value::as_str) else { continue };
                let Ok(number) = raw.parse::<i64>() else { continue };
                if number.to_string() == raw {
                    args.to_mut()[key] = json!(number);
                }
            }
        }
        args
    }
}
#[derive(Clone, Debug, Default)]
pub(super) struct ToolCatalog {
    tools: BTreeMap<String, Tool>,
    pub web: bool,
    hosted_image: bool,
    search: bool,
    lookup: Option<String>,
    invoke: Option<String>,
}
pub(super) fn is_codex_reader(namespace: Option<&str>, name: &str) -> bool {
    name == "mcp__codex_app__read_thread"
        || (name == "read_thread" && matches!(namespace, Some("codex_app" | "mcp__codex_app")))
}

// WorkBuddy exposes the full DelegateTool request at permission time, then
// generates a different toolCallId and forwards only toolId, input and timeout.
// Match the original input, never the order of concurrent callbacks.
#[derive(Default)]
pub(super) struct SpawnOptions {
    pending: BTreeMap<String, (usize, Option<Map<String, Value>>)>,
}

impl SpawnOptions {
    fn record(&mut self, key: String, fields: Map<String, Value>) {
        let (count, options) = self
            .pending
            .entry(key)
            .or_insert_with(|| (0, Some(fields.clone())));
        *count += 1;
        if options.as_ref() != Some(&fields) {
            *options = None;
        }
    }

    pub(super) fn restore<'a>(
        &mut self,
        params: &'a Value,
    ) -> Result<Cow<'a, Value>, ServiceError> {
        if self.pending.is_empty() {
            return Ok(Cow::Borrowed(params));
        }
        let mut request = decode_delegate_input(params, "/input")?;
        bounded(&request)?;
        let key = digest(&json!([request["toolId"], request["input"]]));
        let Some((count, options)) = self.pending.get_mut(&key) else {
            return Ok(Cow::Borrowed(params));
        };
        let options = options.clone();
        *count -= 1;
        if *count == 0 {
            self.pending.remove(&key);
        }
        let fields = options.ok_or_else(|| invalid(
            "Ambiguous parallel spawn_agent options. No agent started for this call. Retry with model and reasoning_effort inside input.",
        ))?;
        if fields.is_empty() {
            return Ok(Cow::Borrowed(params));
        }
        request.to_mut()["input"]
            .as_object_mut()
            .ok_or_else(|| invalid("Delegate input must be an object"))?
            .extend(fields);
        Ok(request)
    }
}

impl ToolCatalog {
    fn client_tool(&self, name: &str) -> Option<&Tool> {
        self.tools.values().find(|t| t.namespace.is_none() && t.name == name)
    }

    pub(super) fn supports(&self, name: &str) -> bool {
        self.client_tool(name).is_some()
    }

    /// Use exactly the declaration sent by this client, including its schema.
    /// A namespaced MCP tool with the same short name is not interchangeable.
    pub(super) fn client_item(&self, name: &str, args: Value, id: &str) -> Option<Value> {
        let tool = self.client_tool(name)?;
        self.call_item(&json!({"toolId":tool.alias,"input":args}), id).ok()
    }

    pub(super) fn client_field(&self, name: &str, field: &str) -> bool {
        self.client_tool(name).is_some_and(|tool| tool.schema["properties"].get(field).is_some())
    }

    pub(super) fn from_request(body:&Value)->Result<Self,ServiceError>{
        let mut catalog=Self::from_tools(body.get("tools"))?;
        catalog.web &= body["tool_choice"]!="none";
        Ok(catalog)
    }

    pub(super) fn can_query_codex(&self) -> bool {
        self.search || self.tools.values().any(|t| {
            is_codex_reader(t.namespace.as_deref(), &t.name)
        })
    }

    pub(super) fn from_tools(tools: Option<&Value>) -> Result<Self, ServiceError> {
        let mut catalog = Self::parse_declarations(tools)?;
        catalog.prepare_directory()?;
        Ok(catalog)
    }

    fn parse_declarations(tools: Option<&Value>) -> Result<Self, ServiceError> {
        let mut catalog = Self::default();
        let Some(value) = tools else {
            return Ok(catalog);
        };
        let declarations = value
            .as_array()
            .ok_or_else(|| invalid("Tools must be an array"))?;
        for declaration in declarations {
            if super::client_tool_discovery::client_declaration(declaration) {
                let tool=super::client_tool_discovery::lower_declaration(declaration,"tool_search")?;
                catalog.add(&tool,None,None)?;
                catalog.search=true;
            } else if declaration["type"] == "image_generation" {
                catalog.hosted_image = true;
                catalog.add(&json!({"type":"function","name":"codex_generate_image",
                    "description":"Generate an image using the configured Codex image source. The image is displayed directly to the user.",
                    "parameters":{"type":"object","properties":{"prompt":{"type":"string"}},
                        "required":["prompt"],"additionalProperties":false}
                }),None,None)?;
            } else if super::anthropic_search::is_tool(declaration) {
                // The native search providers cannot enforce custom allowlists or cached-only searches.
                catalog.web = declaration["external_web_access"] != false
                    && declaration["filters"].is_null();
            } else {
                catalog.add(declaration, None, None)?;
            }
        }
        Ok(catalog)
    }
    fn add(
        &mut self,
        declaration: &Value,
        inherited_namespace: Option<&str>,
        namespace_description: Option<std::sync::Arc<str>>,
    ) -> Result<(), ServiceError> {
        let object = declaration
            .as_object()
            .ok_or_else(|| invalid("Tool declaration must be an object"))?;
        let kind = text(declaration, "type")?;
        if kind == "namespace" {
            if inherited_namespace.is_some() {
                return Err(invalid("Nested tool namespaces are unsupported"));
            }
            only(object, &["type", "name", "description", "tools"])?;
            let namespace = text(declaration, "name")?;
            if !identifier(namespace) {
                return Err(invalid("Invalid tool namespace"));
            }
            let description =
                tool_description(declaration, namespace, MAX_NAMESPACE_DESCRIPTION_BYTES)?;
            let children = declaration
                .get("tools")
                .and_then(Value::as_array)
                .ok_or_else(|| invalid("Namespace tools must be an array"))?;
            let parent =
                (!description.is_empty()).then(|| std::sync::Arc::<str>::from(description));
            for child in children {
                self.add(
                    child,
                    Some(namespace),
                    parent.clone(),
                )?;
            }
            return Ok(());
        }
        if !matches!(kind, "function" | "custom") {
            return Err(invalid(
                "Hosted or unknown tools are not supported by WorkBuddy delegate",
            ));
        }
        only(
            object,
            &[
                "type",
                "name",
                "namespace",
                "description",
                "parameters",
                "strict",
                "defer_loading",
                "format",
            ],
        )?;
        let name = text(declaration, "name")?;
        if !identifier(name) {
            return Err(invalid("Invalid tool name"));
        }
        let declared_namespace = declaration
            .get("namespace")
            .map(|v| {
                v.as_str()
                    .filter(|s| identifier(s))
                    .ok_or_else(|| invalid("Invalid tool namespace"))
            })
            .transpose()?;
        if inherited_namespace.is_some()
            && declared_namespace.is_some()
            && inherited_namespace != declared_namespace
        {
            return Err(invalid("Conflicting tool namespaces"));
        }
        let namespace = inherited_namespace
            .or(declared_namespace)
            .map(str::to_owned);
        for field in ["strict", "defer_loading"] {
            if declaration.get(field).is_some_and(|v| !v.is_boolean()) {
                return Err(invalid("Invalid tool boolean field"));
            }
        }
        let custom = kind == "custom";
        let label = namespace.as_ref().map_or_else(|| name.to_owned(), |ns| format!("{ns}.{name}"));
        let mut description = tool_description(declaration, &label, MAX_BYTES)?.to_owned();
        let mut exec_grammar = false;
        let schema = if custom {
            if declaration.get("parameters").is_some() || declaration.get("strict").is_some() {
                return Err(invalid("Custom tools cannot have function parameters"));
            }
            if let Some(format) = declaration.get("format") {
                let o = format
                    .as_object()
                    .ok_or_else(|| invalid("Invalid custom tool format"))?;
                if format["type"] == "text" {
                    only(o, &["type"])?;
                } else if format["type"] == "grammar" && format["syntax"] == "lark"
                    && (name == "apply_patch" || (namespace.as_deref() == Some("functions") && name == "exec"))
                {
                    only(o, &["type", "syntax", "definition"])?;
                    let grammar = format["definition"].as_str().unwrap_or_default();
                    if grammar.len() > 16_384 {
                        return Err(limit("grammar.bytes", grammar.len(), 16_384));
                    }
                    exec_grammar = name == "exec";
                    if grammar.is_empty() || (exec_grammar && !codex_exec_grammar(grammar)) {
                        return Err(ServiceError::new(400, "workbuddy_delegate_invalid",
                            format!("{label}.format.definition: Unsupported custom tool grammar")));
                    }
                    // The client owns execution. ACP transports the original source verbatim.
                    description.push_str(if exec_grammar {
                        "\n\nThe input must match this Codex exec grammar:\n"
                    } else {
                        "\n\nThe input must match this Codex patch grammar:\n"
                    });
                    description.push_str(grammar);
                } else {
                    return Err(ServiceError::new(400, "workbuddy_delegate_invalid",
                        format!("{label}.format: Unsupported custom tool format")));
                }
            }
            let mut schema = json!({"type":"object","properties":{"input":{"type":"string"}},"required":["input"],"additionalProperties":false});
            if exec_grammar {
                schema["properties"]["input"]["minLength"] = json!(1);
            }
            schema
        } else {
            if declaration.get("format").is_some() {
                return Err(invalid("Function tools cannot have custom format"));
            }
            declaration
                .get("parameters")
                .cloned()
                .unwrap_or_else(|| json!({"type":"object"}))
        };
        check_schema_for(&schema, Some(&label))?;
        let alias = format!("codex_{}", &digest(&json!([kind, namespace, name]))[..32]);
        if self.tools.contains_key(&alias) {
            return Err(invalid("Duplicate tool identity"));
        }
        self.tools.insert(
            alias.clone(),
            Tool {
                alias,
                name: name.to_owned(),
                namespace,
                custom,
                exec_grammar,
                description,
                namespace_description,
                deferred: false,
                schema,
            },
        );
        Ok(())
    }
    pub(super) fn delegate_definitions(&self) -> Vec<Value> {
        self.tools.values().filter(|t| !t.deferred).map(Tool::definition).collect()
    }

    pub(super) fn mcp_definitions(&self) -> Vec<Value> {
        self.tools.values().filter(|t| !t.deferred).map(Tool::mcp_definition).collect()
    }

    // Search results belong to this actor only. Resolve the alias before decoding
    // arguments: a discovered schema must never override a declared tool.
    fn discovered_alias(&self, alias: &str) -> bool {
        self.search && !self.tools.contains_key(alias)
    }

    pub(super) fn catalog_for<'a>(&'a self, discovered: &'a Self, alias: &str) -> &'a Self {
        if self.discovered_alias(alias) {
            discovered
        } else {
            self
        }
    }

    pub(super) fn session_mcp_definitions(&self, discovered: &Self) -> Vec<Value> {
        let mut definitions = self.mcp_definitions();
        definitions.extend(
            discovered.tools.values()
                .filter(|tool| self.discovered_alias(&tool.alias))
                .map(Tool::mcp_definition),
        );
        definitions
    }

    fn call_params<'a>(&self, params: &'a Value, mcp: bool) -> Result<Cow<'a, Value>, ServiceError> {
        let mut params = decode_delegate_input(params, "/input")?;
        // Antigravity injects toolSummary as presentation metadata unless the
        // registered tool explicitly declares it as an argument.
        if mcp && params["input"].get("toolSummary").is_some()
            && self.tools.get(params["toolId"].as_str().unwrap_or_default())
                .is_some_and(|tool| tool.schema.pointer("/properties/toolSummary").is_none())
        {
            if let Some(input) = params.to_mut()["input"].as_object_mut() {
                input.remove("toolSummary");
            }
        }
        Ok(params)
    }

    pub(super) fn valid_mcp_permission(&self, name: &str, input: &Value) -> bool {
        self.call_params(&json!({"toolId":name,"input":input}), true)
            .is_ok_and(|params| self.checked_call(&params, false).is_ok())
    }
    pub(super) fn plan_item(&self, plan:Value, id:&str)->Option<Value>{
        let tool=self.tools.values().find(|t|t.name=="update_plan" && !t.custom && t.namespace.is_none())?;
        self.call_item(&json!({"toolId":tool.alias,"input":{"plan":plan}}),id).ok()
    }

    pub(super) fn accept_discovery(
        &mut self, tools: &Value, changed: &mut BTreeSet<String>,
    ) -> Result<Value, ServiceError> {
        let catalog = Self::parse_declarations(Some(tools))?;
        let definitions = catalog.delegate_definitions();
        for (alias, tool) in catalog.tools {
            if self.tools.get(&alias) != Some(&tool) {
                changed.insert(alias.clone());
                self.tools.insert(alias, tool);
            }
        }
        Ok(json!({"instructions":"Use call_discovered_tool with the matching id as toolId and an input object.","tools":definitions}))
    }

    pub(super) fn delegate_updates(&self, discovered: &Self, changed: BTreeSet<String>) -> Vec<Value> {
        changed.into_iter().filter(|alias| self.discovered_alias(alias))
            .filter_map(|alias| discovered.tools.get(&alias).map(Tool::definition))
            .collect()
    }

    pub(super) fn route_call(
        &self,
        params: &Value,
        id: &str,
        discovered: &ToolCatalog,
        mcp: bool,
    ) -> Result<Value, ServiceError> {
        let alias = params["toolId"].as_str().unwrap_or_default();
        if self.discovered_alias(alias) {
            let params = discovered.call_params(params, mcp)?;
            return discovered.call_item(&params, id);
        }
        let params = self.call_params(params, mcp)?;
        if let Some(tool) = self.tools.get(alias).filter(|t| t.namespace.is_none()) {
            if self.lookup.as_ref() == Some(&tool.name) {
                let (_, args) = self.checked_call(&params, false)?;
                return Ok(self.page(&args));
            }
            if self.invoke.as_ref() == Some(&tool.name) {
                let (_, args) = self.checked_call(&params, false)?;
                let target = args["toolId"].as_str().unwrap_or_default();
                let from_search = self.search && discovered.tools.contains_key(target);
                if !from_search && !self.tools.get(target).is_some_and(|t| t.deferred) {
                    return Err(invalid("Expected a tool id returned by search"));
                }
                return self.catalog_for(discovered, target).call_item(&args, id);
            }
        }
        let mut item=self.call_item(&params,id)?;
        if self.hosted_image && item["name"]=="codex_generate_image" && item.get("namespace").is_none() {
            item["type"]=json!("acp_image_request");
        }
        Ok(item)
    }

    pub(super) fn fingerprint(&self) -> String {
        let mut hash = Sha256::new();
        hash.update([self.web as u8, self.search as u8, self.hosted_image as u8]);
        for tool in self.tools.values() {
            hash.update([tool.deferred as u8]);
            hash.update(digest(&tool.definition()));
        }
        format!("{:x}", hash.finalize())
    }
    fn checked_call<'a>(
        &'a self,
        params: &'a Value,
        permission: bool,
    ) -> Result<(&'a Tool, std::borrow::Cow<'a, Value>), ServiceError> {
        bounded(params)?;
        let object = params
            .as_object()
            .ok_or_else(|| invalid("Delegate parameters must be an object"))?;
        if permission {
            only(object, &["toolId", "input", "timeout"])?;
        } else {
            only(
                object,
                &["sessionId", "toolCallId", "toolId", "input", "timeout"],
            )?;
            // Installed ACP emits this opaque presentation identifier in the
            // delegate callback, but not in permission rawInput. It is neither
            // the public Codex call ID nor a connection/RPC ownership proof.
            if params.get("toolCallId").is_some_and(|value| {
                value
                    .as_str()
                    .is_none_or(|id| id.is_empty() || id.len() > 256)
            }) {
                return Err(invalid("Invalid delegate tool-call presentation ID"));
            }
        }
        if params.get("sessionId").is_some_and(|v| !v.is_string()) {
            return Err(invalid("Invalid delegate session ID"));
        }
        if params
            .get("timeout")
            .is_some_and(|v| v.as_u64().is_none_or(|n| n == 0 || n > 3_600_000))
        {
            return Err(invalid("Invalid delegate timeout"));
        }
        let alias = text(params, "toolId")?;
        let tool = self
            .tools
            .get(alias)
            .ok_or_else(|| invalid("Undeclared delegate tool"))?;
        let input = params
            .get("input")
            .ok_or_else(|| invalid("Delegate input is missing"))?;
        if !input.is_object() {
            return Err(invalid("Delegate input must be an object"));
        }
        if tool.exec_grammar {
            let source = input["input"].as_str().unwrap_or_default().trim_start_matches([' ', '\t']);
            if source.starts_with("// @exec:") && !source.split_once('\n').is_some_and(|(_, body)| !body.is_empty()) {
                return Err(invalid("functions.exec.input: expected source after @exec pragma"));
            }
        }
        let input = tool.arguments(input);
        validate_schema(&tool.schema, &input).map_err(|mut error| {
            if error.code == "workbuddy_delegate_invalid" {
                if let Some(properties) = tool.schema["properties"].as_object() {
                    let fields = properties.iter().map(|(key, field)| {
                        format!("{key} ({})", field["type"].as_str().unwrap_or("value"))
                    }).collect::<Vec<_>>().join(", ");
                    error.message = format!("Invalid arguments for {}. No tool ran. Retry using the declared fields: {fields}", tool.name);
                }
            }
            error
        })?;
        Ok((tool, input))
    }
    pub(super) fn call_item(
        &self,
        params: &Value,
        public_call_id: &str,
    ) -> Result<Value, ServiceError> {
        if !identifier(public_call_id) {
            return Err(invalid("Invalid public call ID"));
        }
        let (tool, input) = self.checked_call(params, false)?;
        if self.search && tool.name=="tool_search" && tool.namespace.is_none() {
            return Ok(json!({"id":format!("tsc_{public_call_id}"),"type":"tool_search_call","call_id":public_call_id,
                "status":"completed","execution":"client","arguments":input.as_ref()}));
        }
        let prefix = if tool.custom { "ctc" } else { "fc" };
        let mut item = json!({"id":format!("{prefix}_{}", &digest(&json!([public_call_id,tool.alias]))[..32]),"type":if tool.custom {"custom_tool_call"} else {"function_call"},"status":"completed","call_id":public_call_id,"name":tool.name});
        if let Some(namespace) = &tool.namespace {
            item["namespace"] = json!(namespace);
        }
        if tool.custom {
            item["input"] = input["input"].clone();
        } else {
            item["arguments"] =
                json!(serde_json::to_string(&input).map_err(|_| invalid("Invalid function input"))?);
            // ACP supplies validated JSON, not encrypted tool arguments. Without
            // this marker Codex wraps the task in an opaque agent_message part.
            super::agent_communication::declare_plaintext_message(&mut item);
        }
        Ok(item)
    }
    pub(super) fn validate_permission(
        &self,
        discovered: &Self,
        pending: &mut SpawnOptions,
        params: &Value,
    ) -> bool {
        let Ok(params) = decode_delegate_input(params, "/toolCall/rawInput/input") else {
            return false;
        };
        let call = &params["toolCall"];
        if bounded(&params).is_err() || call["_meta"]["codebuddy.ai/toolName"] != "DelegateTool" {
            return false;
        }
        let raw = &call["rawInput"];
        let Some(alias) = raw["toolId"].as_str() else {
            return false;
        };
        let catalog = self.catalog_for(discovered, alias);
        let Some(tool) = catalog.tools.get(alias) else {
            return false;
        };
        if tool.name != "spawn_agent"
            || tool.custom
            || !matches!(tool.namespace.as_deref(), None | Some("multi_agent_v1"))
        {
            return catalog.checked_call(raw, true).is_ok();
        }
        let Some(input) = raw["input"].as_object() else {
            return false;
        };
        let mut normalized = Cow::Borrowed(raw);
        let mut fields = Map::new();
        for key in ["model", "reasoning_effort"] {
            let Some(value) = raw.get(key) else { continue };
            if tool.schema["properties"].get(key).is_none()
                || input.get(key).is_some_and(|existing| existing != value)
            {
                return false;
            }
            let request = normalized.to_mut();
            let Some(envelope) = request.as_object_mut() else {
                return false;
            };
            envelope.remove(key);
            request["input"][key] = value.clone();
            fields.insert(key.to_owned(), value.clone());
        }
        if catalog.checked_call(&normalized, true).is_err() {
            return false;
        }
        pending.record(digest(&json!([alias, input])), fields);
        true
    }
}

// Exact decimal comparisons avoid f64 rounding accepting out-of-schema values.
#[derive(Clone, Debug)]
struct Decimal {
    negative: bool,
    digits: String,
    exponent: i32,
}
impl Decimal {
    fn parse(v: &Value) -> Result<Self, ServiceError> {
        let n = v
            .as_number()
            .ok_or_else(|| invalid("Schema bound must be a number"))?
            .to_string();
        if n.len() > 256 {
            return Err(limit("number.bytes", n.len(), 256));
        }
        let negative = n.starts_with('-');
        let unsigned = n.trim_start_matches('-');
        let (mantissa, exp) = match unsigned.split_once(['e', 'E']) {
            Some((m, e)) => (m, e.parse::<i32>().map_err(|_| limit("number.absolute_exponent", ">2147483647", 4096))?),
            None => (unsigned, 0),
        };
        if !(-4096..=4096).contains(&exp) {
            return Err(limit("number.absolute_exponent", exp.unsigned_abs() as usize, 4096));
        }
        let fraction = mantissa.split_once('.').map_or(0, |(_, f)| f.len());
        let mut digits = mantissa.replace('.', "").trim_start_matches('0').to_owned();
        let mut exponent = exp - fraction as i32;
        if digits.is_empty() {
            return Ok(Self {
                negative: false,
                digits: "0".into(),
                exponent: 0,
            });
        }
        while digits.ends_with('0') {
            digits.pop();
            exponent += 1;
        }
        Ok(Self {
            negative,
            digits,
            exponent,
        })
    }
    fn cmp(&self, other: &Self) -> Ordering {
        if self.digits == "0" && other.digits == "0" {
            return Ordering::Equal;
        }
        if self.negative != other.negative {
            return if self.negative {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let magnitude = if self.digits == "0" {
            Ordering::Less
        } else if other.digits == "0" {
            Ordering::Greater
        } else {
            let left = self.digits.len() as i32 + self.exponent;
            let right = other.digits.len() as i32 + other.exponent;
            left.cmp(&right).then_with(|| {
                for i in 0..self.digits.len().max(other.digits.len()) {
                    let a = self.digits.as_bytes().get(i).copied().unwrap_or(b'0');
                    let b = other.digits.as_bytes().get(i).copied().unwrap_or(b'0');
                    if a != b {
                        return a.cmp(&b);
                    }
                }
                Ordering::Equal
            })
        };
        if self.negative {
            magnitude.reverse()
        } else {
            magnitude
        }
    }
}
fn same_json(a: &Value, b: &Value) -> Result<bool, ServiceError> {
    Ok(match (a, b) {
        (Value::Number(_), Value::Number(_)) => {
            Decimal::parse(a)?.cmp(&Decimal::parse(b)?) == Ordering::Equal
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                false
            } else {
                let mut equal = true;
                for (a, b) in a.iter().zip(b) {
                    equal &= same_json(a, b)?;
                }
                equal
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            if a.len() != b.len() {
                false
            } else {
                let mut equal = true;
                for (key, a) in a {
                    equal &= if let Some(b) = b.get(key) {
                        same_json(a, b)?
                    } else {
                        false
                    };
                }
                equal
            }
        }
        _ => a == b,
    })
}
fn reference<'a>(root: &'a Value, value: &Value) -> Result<&'a Value, ServiceError> {
    let reference = value
        .as_str()
        .ok_or_else(|| invalid("Schema reference must be text"))?;
    if reference == "#" {
        return Ok(root);
    }
    if !reference.starts_with("#/") {
        return Err(invalid(
            "Only local JSON pointer schema references are supported",
        ));
    }
    let target = root
        .pointer(&reference[1..])
        .ok_or_else(|| invalid("Unresolved local schema reference"))?;
    if !target.is_object() && !target.is_boolean() {
        return Err(invalid("Reference does not target a schema"));
    }
    Ok(target)
}
fn schema_count(value: &Value) -> Result<u64, ServiceError> {
    value
        .as_u64()
        .filter(|n| *n <= MAX_BYTES as u64)
        .ok_or_else(|| invalid("Invalid schema size bound"))
}
fn check_schema(root: &Value) -> Result<(), ServiceError> {
    check_schema_for(root, None)
}

fn check_schema_for(root: &Value, tool: Option<&str>) -> Result<(), ServiceError> {
    bounded_input(root, "schema.bytes", MAX_BYTES)?;
    fn check<'a>(
        root: &'a Value,
        value: &'a Value,
        path: &mut Vec<&'a str>,
        tool_schema: bool,
        depth: usize,
        nodes: &mut usize,
        references: &mut BTreeSet<String>,
    ) -> Result<(), ServiceError> {
        *nodes += 1;
        if depth > MAX_DEPTH {
            return Err(limit("schema.depth", depth, MAX_DEPTH));
        }
        if *nodes > MAX_SCHEMA_NODES {
            return Err(limit("schema.nodes", *nodes, MAX_SCHEMA_NODES));
        }
        if value.is_boolean() {
            return Ok(());
        }
        let object = value
            .as_object()
            .ok_or_else(|| invalid("Schema must be an object or boolean"))?;
        for (key, value) in object {
            path.push(if identifier(key) || key.starts_with('$') && identifier(&key[1..]) { key } else { "?" });
            match key.as_str() {
                "$ref" => {
                    let target = reference(root, value)?;
                    if references.insert(value.as_str().unwrap().to_owned()) {
                        check(root, target, path, tool_schema, depth + 1, nodes, references)?;
                    }
                }
                "$defs" | "definitions" | "properties" => {
                    let schemas = value
                        .as_object()
                        .ok_or_else(|| invalid("Schema map must be an object"))?;
                    for (name, child) in schemas {
                        path.push(if identifier(name) { name } else { "?" });
                        check(root, child, path, tool_schema, depth + 1, nodes, references)?;
                        path.pop();
                    }
                }
                "additionalProperties" | "items" | "not" => {
                    check(root, value, path, tool_schema, depth + 1, nodes, references)?
                }
                "anyOf" | "oneOf" | "allOf" => {
                    let schemas = value
                        .as_array()
                        .filter(|a| !a.is_empty())
                        .ok_or_else(|| invalid("Schema alternatives must be a nonempty array"))?;
                    for child in schemas {
                        check(root, child, path, tool_schema, depth + 1, nodes, references)?;
                    }
                }
                "type" => {
                    let types: Vec<&str> = match value {
                        Value::String(s) => vec![s.as_str()],
                        Value::Array(a) if !a.is_empty() => a
                            .iter()
                            .map(|v| v.as_str().ok_or_else(|| invalid("Invalid schema type")))
                            .collect::<Result<_, _>>()?,
                        _ => return Err(invalid("Invalid schema type")),
                    };
                    let mut seen = BTreeSet::new();
                    for t in types {
                        if !matches!(
                            t,
                            "object"
                                | "array"
                                | "string"
                                | "integer"
                                | "number"
                                | "boolean"
                                | "null"
                        ) || !seen.insert(t)
                        {
                            return Err(invalid("Unknown or duplicate schema type"));
                        }
                    }
                }
                "required" => {
                    let required = value
                        .as_array()
                        .ok_or_else(|| invalid("Schema required must be an array"))?;
                    let mut seen = BTreeSet::new();
                    for field in required {
                        let field = field
                            .as_str()
                            .ok_or_else(|| invalid("Required property must be text"))?;
                        if !seen.insert(field) {
                            return Err(invalid("Duplicate required property"));
                        }
                    }
                }
                "enum" => {
                    if value.as_array().is_none_or(|a| a.is_empty()) {
                        return Err(invalid("Schema enum must be nonempty"));
                    }
                }
                "pattern" => {
                    let pattern = value.as_str().ok_or_else(|| invalid("Expected a JSON Schema pattern string"))?;
                    regex::Regex::new(pattern).map_err(|_| invalid("Invalid or unsupported JSON Schema pattern"))?;
                }
                "format" if value == "uri" => {}
                "const" | "default" | "examples" => {}
                "minLength" | "maxLength" | "minItems" | "maxItems" | "minProperties"
                | "maxProperties" => {
                    schema_count(value)?;
                }
                "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum" => {
                    Decimal::parse(value)?;
                }
                "multipleOf" => {
                    let divisor = Decimal::parse(value)?;
                    if divisor.negative || divisor.digits == "0" || divisor.digits.len() > 18 {
                        return Err(invalid("Unsupported or nonpositive schema multipleOf"));
                    }
                }
                // Annotation only. Preserve it in the advertised schema and still
                // validate the original field type and every other constraint.
                "encrypted" if tool_schema && matches!(path.as_slice(), [.., "properties", _, "encrypted"]) => {
                    if !value.is_boolean() {
                        return Err(invalid("Schema annotation must be boolean"));
                    }
                }
                "uniqueItems" | "deprecated" | "readOnly" | "writeOnly" => {
                    if !value.is_boolean() {
                        return Err(invalid("Schema annotation must be boolean"));
                    }
                }
                "title" | "description" | "$comment" => {
                    if !value.is_string() {
                        return Err(invalid("Schema annotation must be text"));
                    }
                }
                "$schema" => {
                    if !matches!(
                        value.as_str(),
                        Some(
                            "https://json-schema.org/draft/2020-12/schema"
                                | "https://json-schema.org/draft/2019-09/schema"
                                | "http://json-schema.org/draft-07/schema#"
                        )
                    ) {
                        return Err(invalid("Unsupported schema dialect"));
                    }
                }
                _ => {
                    return Err(invalid(
                        "Unsupported JSON Schema keyword; validation cannot be bypassed",
                    ))
                }
            }
            path.pop();
        }
        Ok(())
    }
    let mut path = vec!["parameters"];
    check(root, root, &mut path, tool.is_some(), 0, &mut 0, &mut BTreeSet::from(["#".to_owned()]))
        .map_err(|mut error| {
            if let Some(name) = tool {
                error.message = format!("{name}.{}: {}", path.join("."), error.message);
            }
            error
        })
}
fn validate_schema(root: &Value, input: &Value) -> Result<(), ServiceError> {
    bounded(input)?;
    fn validate(
        root: &Value,
        schema: &Value,
        value: &Value,
        depth: usize,
        steps: &mut usize,
    ) -> Result<(), ServiceError> {
        *steps += 1;
        if depth > MAX_DEPTH {
            return Err(limit("schema.depth", depth, MAX_DEPTH));
        }
        if *steps > MAX_STEPS {
            return Err(limit("validation.steps", *steps, MAX_STEPS));
        }
        let mismatch = || invalid("Delegate input does not match its declared schema");
        if schema == &Value::Bool(true) {
            return Ok(());
        }
        if schema == &Value::Bool(false) {
            return Err(mismatch());
        }
        if let Some(reference_value) = schema.get("$ref") {
            validate(
                root,
                reference(root, reference_value)?,
                value,
                depth + 1,
                steps,
            )?;
        }
        if let Some(kind) = schema.get("type") {
            let types: Vec<&str> = if let Some(s) = kind.as_str() {
                vec![s]
            } else {
                kind.as_array()
                    .unwrap()
                    .iter()
                    .filter_map(Value::as_str)
                    .collect()
            };
            let integer = if value.is_number() {
                Decimal::parse(value)?.exponent >= 0
            } else {
                false
            };
            if !types.iter().any(|kind| match *kind {
                "object" => value.is_object(),
                "array" => value.is_array(),
                "string" => value.is_string(),
                "integer" => integer,
                "number" => value.is_number(),
                "boolean" => value.is_boolean(),
                "null" => value.is_null(),
                _ => false,
            }) {
                return Err(mismatch());
            }
        }
        if let Some(constant) = schema.get("const") {
            if !same_json(constant, value)? {
                return Err(mismatch());
            }
        }
        if let Some(alternatives) = schema.get("enum").and_then(Value::as_array) {
            let mut found = false;
            for alternative in alternatives {
                found |= same_json(alternative, value)?;
            }
            if !found {
                return Err(mismatch());
            }
        }
        for keyword in ["anyOf", "oneOf", "allOf"] {
            if let Some(alternatives) = schema.get(keyword).and_then(Value::as_array) {
                let mut matches = 0;
                for alternative in alternatives {
                    match validate(root, alternative, value, depth + 1, steps) {
                        Ok(()) => matches += 1,
                        Err(e) if e.code == LIMIT_CODE => return Err(e),
                        Err(_) => {}
                    }
                }
                if (keyword == "anyOf" && matches == 0)
                    || (keyword == "oneOf" && matches != 1)
                    || (keyword == "allOf" && matches != alternatives.len())
                {
                    return Err(mismatch());
                }
            }
        }
        if let Some(negated) = schema.get("not") {
            match validate(root, negated, value, depth + 1, steps) {
                Ok(()) => return Err(mismatch()),
                Err(e) if e.code == LIMIT_CODE => return Err(e),
                Err(_) => {}
            }
        }
        if let Some(object) = value.as_object() {
            for (keyword, exceeds) in [("minProperties", false), ("maxProperties", true)] {
                if let Some(bound) = schema.get(keyword) {
                    let n = schema_count(bound)? as usize;
                    if if exceeds {
                        object.len() > n
                    } else {
                        object.len() < n
                    } {
                        return Err(mismatch());
                    }
                }
            }
            if let Some(required) = schema.get("required").and_then(Value::as_array) {
                for key in required {
                    if !object.contains_key(key.as_str().unwrap()) {
                        return Err(mismatch());
                    }
                }
            }
            let properties = schema.get("properties").and_then(Value::as_object);
            for (key, child) in object {
                if let Some(child_schema) = properties.and_then(|p| p.get(key)) {
                    validate(root, child_schema, child, depth + 1, steps)?;
                } else if let Some(additional) = schema.get("additionalProperties") {
                    validate(root, additional, child, depth + 1, steps)?;
                }
            }
        }
        if let Some(array) = value.as_array() {
            for (keyword, exceeds) in [("minItems", false), ("maxItems", true)] {
                if let Some(bound) = schema.get(keyword) {
                    let n = schema_count(bound)? as usize;
                    if if exceeds {
                        array.len() > n
                    } else {
                        array.len() < n
                    } {
                        return Err(mismatch());
                    }
                }
            }
            if schema.get("uniqueItems") == Some(&Value::Bool(true)) {
                if array.len() > 512 {
                    return Err(limit("uniqueItems.length", array.len(), 512));
                }
                for i in 0..array.len() {
                    for other in &array[..i] {
                        *steps += 1;
                        if *steps > MAX_STEPS {
                            return Err(limit("validation.steps", *steps, MAX_STEPS));
                        }
                        if same_json(&array[i], other)? {
                            return Err(mismatch());
                        }
                    }
                }
            }
            if let Some(items) = schema.get("items") {
                for child in array {
                    validate(root, items, child, depth + 1, steps)?;
                }
            }
        }
        if let Some(string) = value.as_str() {
            if let Some(pattern) = schema.get("pattern").and_then(Value::as_str) {
                let re = regex::Regex::new(pattern).map_err(|_| mismatch())?;
                if !re.is_match(string) { return Err(mismatch()); }
            }
            if schema.get("format").and_then(Value::as_str) == Some("uri")
                && (string.chars().any(|c| c.is_control() || c.is_whitespace()) || url::Url::parse(string).is_err())
            {
                return Err(mismatch());
            }
            for (keyword, exceeds) in [("minLength", false), ("maxLength", true)] {
                if let Some(bound) = schema.get(keyword) {
                    let n = schema_count(bound)? as usize;
                    if if exceeds {
                        string.chars().count() > n
                    } else {
                        string.chars().count() < n
                    } {
                        return Err(mismatch());
                    }
                }
            }
        }
        if value.is_number() {
            let number = Decimal::parse(value)?;
            for keyword in ["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"] {
                if let Some(bound) = schema.get(keyword) {
                    let comparison = number.cmp(&Decimal::parse(bound)?);
                    if match keyword {
                        "minimum" => comparison == Ordering::Less,
                        "maximum" => comparison == Ordering::Greater,
                        "exclusiveMinimum" => comparison != Ordering::Greater,
                        _ => comparison != Ordering::Less,
                    } {
                        return Err(mismatch());
                    }
                }
            }
            if let Some(divisor) = schema.get("multipleOf") {
                let divisor = Decimal::parse(divisor)?;
                if number.digits != "0" {
                    if number.exponent < divisor.exponent {
                        return Err(mismatch());
                    }
                    let denominator = divisor.digits.parse::<u64>()
                        .map_err(|_| limit("multipleOf.significand", ">18446744073709551615", u64::MAX))?;
                    let mut remainder = 0_u128;
                    for digit in number.digits.bytes() {
                        *steps += 1;
                        if *steps > MAX_STEPS {
                            return Err(limit("validation.steps", *steps, MAX_STEPS));
                        }
                        remainder =
                            (remainder * 10 + u128::from(digit - b'0')) % u128::from(denominator);
                    }
                    for _ in 0..number.exponent - divisor.exponent {
                        if remainder == 0 {
                            break;
                        }
                        *steps += 1;
                        if *steps > MAX_STEPS {
                            return Err(limit("validation.steps", *steps, MAX_STEPS));
                        }
                        remainder = remainder * 10 % u128::from(denominator);
                    }
                    if remainder != 0 {
                        return Err(mismatch());
                    }
                }
            }
        }
        Ok(())
    }
    validate(root, root, input, 0, &mut 0)
}

pub(super) fn message_text(item: &Value) -> Result<Vec<&str>, ServiceError> {
    let content = item
        .get("content")
        .ok_or_else(|| invalid("Message content is missing"))?;
    if let Some(text) = content.as_str() {
        return Ok(vec![text]);
    }
    let parts = content
        .as_array()
        .ok_or_else(|| invalid("Only text message content is supported"))?;
    let mut texts = Vec::new();
    for part in parts {
        if item["role"] == "user" && matches!(part["type"].as_str(), Some("input_image" | "input_file")) {
            continue;
        }
        if !matches!(
            part.get("type").and_then(Value::as_str),
            Some("input_text" | "output_text" | "text")
        ) {
            return Err(invalid(
                "Images and unknown message content are unsupported",
            ));
        }
        texts.push(
            part.get("text")
                .and_then(Value::as_str)
                .ok_or_else(|| invalid("Text content must be a string"))?,
        );
    }
    Ok(texts)
}
pub(super) fn check_item(item: &Value) -> Result<(), ServiceError> {
    if !item.is_object() {
        return Err(invalid("Input item must be an object"));
    }
    match item.get("type").and_then(Value::as_str) {
        None | Some("message") => {
            if !matches!(
                item.get("role").and_then(Value::as_str),
                Some("user" | "assistant" | "system" | "developer")
            ) {
                return Err(invalid("Unknown message role"));
            }
            message_text(item)?;
        }
        Some("function_call" | "custom_tool_call") => {
            text(item, "call_id")?;
            text(item, "name")?;
            let field = if item["type"] == "function_call" {
                "arguments"
            } else {
                "input"
            };
            if !item.get(field).is_some_and(Value::is_string) {
                return Err(invalid("Malformed historical tool call"));
            }
            if item.get("namespace").is_some_and(|v| !v.is_string()) {
                return Err(invalid("Invalid historical namespace"));
            }
        }
        Some("function_call_output" | "custom_tool_call_output") => {
            text(item, "call_id")?;
            if item.get("output").is_none() {
                return Err(invalid("Tool output is missing"));
            }
        }
        Some("tool_search_call" | "tool_search_output") => {
            text(item,"call_id")?;
            if item["execution"]=="server" {return Err(invalid("Only client tool search is supported"));}
            if item["type"]=="tool_search_output" && !item["tools"].is_array() {
                return Err(invalid("Tool search output requires tools"));
            }
        }
        Some("additional_tools" | "web_search_call" | "image_generation_call" | "compaction_trigger") => {}
        Some("reasoning") => {} // Opaque history only; never turned into a new prompt or executable call.
        Some("compaction") => { text(item, "encrypted_content")?; }
        _ => return Err(invalid("Unknown or unsupported Responses input item")),
    }
    Ok(())
}
pub(super) fn switch_notice(item: &Value) -> bool {
    item["role"] == "assistant" && item["phase"] == "commentary"
        && (item["id"].as_str().is_some_and(|id| id.starts_with("msg_cockpit_switch_"))
            || item["content"][0]["text"].as_str().or_else(||item["content"].as_str())
                .is_some_and(|s|s.starts_with("[Cockpit] ")))
}

// Codex schedules are inbound turns. They use the function output envelope
// without a matching call, unlike actual tool receipts (which must keep IDs).
fn automation_heartbeat(item: &Value) -> Option<&str> {
    if item["type"] != "function_call_output" || item["namespace"] != "agent"
        || item["name"] != "automation_run" || !item["call_id"].is_null()
    {
        return None;
    }
    item["output"]
        .as_str()
        .filter(|s| super::responses_host_results::is_automation_run_output(s))
}

// A cross-thread delegation is an incoming message, not a receipt from a
// tool run by this thread. Keep the original envelope as plain user text.
fn thread_delegation(item: &Value) -> Option<&str> {
    if item["type"] != "function_call_output"
        || !matches!(item["namespace"].as_str(), Some("codex_app" | "codex_tui"))
        || !matches!(item["name"].as_str(), Some("create_thread" | "send_message_to_thread"))
        || item.get("call_id").is_some()
    {
        return None;
    }
    let text = item["output"].as_str()?;
    let payload = text.trim().strip_prefix("<codex_delegation>")?.strip_suffix("</codex_delegation>")?;
    (!payload.trim().is_empty()).then_some(text)
}

fn heartbeat_rules(item: &Value) -> bool {
    item["role"] == "developer" && message_text(item).is_ok_and(|parts| {
        matches!(parts.as_slice(), [text] if text.trim().starts_with("<heartbeat_instructions>")
            && text.trim().ends_with("</heartbeat_instructions>"))
    })
}

// Codex may send declarations anywhere in the input. They are promoted
// separately from the unmodified request and never represent a turn or receipt.
pub(super) fn additional_tools(item: &Value) -> bool {
    item["type"] == "additional_tools" && item["tools"].is_array() && item.get("call_id").is_none()
}

fn opaque_agent_message(item: &Value) -> bool {
    item["type"] == "agent_message"
        && item.get("call_id").is_none()
        && item["content"].as_array().is_some_and(|parts| {
            !parts.is_empty()
                && parts.iter().any(|p| p["type"] == "encrypted_content")
                && parts.iter().all(|p| {
                    (p["type"] == "input_text" && p["text"].is_string())
                        || (p["type"] == "encrypted_content"
                            && p["encrypted_content"]
                                .as_str()
                                .is_some_and(|s| !s.is_empty()))
                })
        })
}

pub(super) fn input_items(body: &Value) -> Result<Vec<Value>, ServiceError> {
    // Tool schemas are checked individually, independent of the size of
    // the chat history. Retain the transport budget for the whole request.
    let request_bytes = super::request_metrics::json_bytes(body);
    if request_bytes > ACP_INPUT_BYTES {
        return Err(limit("request.bytes", request_bytes, ACP_INPUT_BYTES));
    }
    if let Some(input) = body.get("input") {
        bounded_input(input, "input.bytes", ACP_INPUT_BYTES)?;
    }
    let input = body
        .get("input")
        .ok_or_else(|| invalid("Responses input is required"))?;
    if let Some(text) = input.as_str() {
        return Ok(vec![
            json!({"type":"message","role":"user","content":[{"type":"input_text","text":text}]}),
        ]);
    }
    let items = input
        .as_array()
        .ok_or_else(|| invalid("Responses input must be text or an array"))?;
    let mut normalized = Vec::with_capacity(items.len());
    let antigravity = super::antigravity_acp::is_model(body);
    let acp = antigravity || super::workbuddy_delegate::is_workbuddy_model(body);
    let last_turn = items.iter().rposition(|v| {
        (v.get("type").is_none_or(|t| t == "message")
            && matches!(v["role"].as_str(), Some("user" | "assistant"))
            && !switch_notice(v))
            || (v["type"] == "agent_message" && !opaque_agent_message(v))
            || (acp && (automation_heartbeat(v).is_some() || thread_delegation(v).is_some()))
            || v["type"] == "compaction"
    });
    let mut superseded_rules_end = 0;
    for (index, original) in items.iter().enumerate() {
        if antigravity && additional_tools(original) {
            continue;
        }
        if index < superseded_rules_end && heartbeat_rules(original) {
            continue;
        }
        if let Some(text) = acp.then(|| automation_heartbeat(original)).flatten() {
            // After a failed schedule Codex can resend the trigger and its
            // developer instructions immediately before a manual retry. Never
            // submit those as a second active task. Keep unrelated context.
            let next = index + 1 + items[index + 1..].iter()
                .take_while(|v| context_message(v) || additional_tools(v))
                .count();
            if items.get(next).is_some_and(|v| v["role"] == "user"
                || v["type"] == "agent_message" || automation_heartbeat(v).is_some()
                || thread_delegation(v).is_some())
            {
                superseded_rules_end = next;
                continue;
            }
            normalized.push(json!({"type":"message","role":"user",
                "content":[{"type":"input_text","text":text}]}));
            continue;
        }
        if let Some(text) = acp.then(|| thread_delegation(original)).flatten() {
            normalized.push(json!({"type":"message","role":"user",
                "content":[{"type":"input_text","text":text}]}));
            continue;
        }
        let mut item = original.clone();
        // Codex dispatches subagent tasks and follow-ups as AgentMessage.
        // Retain author/recipient for history identity, never infer a privileged role.
        if item["type"] == "agent_message" {
            // Earlier non-ACP turns can leave opaque encrypted_content
            // agent_message items in history. Skip them once superseded by a
            // later turn instead of blocking replay or forwarding ciphertext.
            if opaque_agent_message(&item) && last_turn.is_some_and(|last| index < last) {
                continue;
            }
            let parts = item["content"].as_array().ok_or_else(|| invalid("Missing agent message content"))?;
            if parts.is_empty() || parts.iter().any(|p| p["type"] != "input_text" || !p["text"].is_string())
                || item.get("call_id").is_some()
            {
                return Err(invalid("Delegate agent messages require plaintext input_text parts"));
            }
            item["type"] = json!("message");
            item["role"] = json!("user");
        }
        check_item(&item)?;
        if !switch_notice(&item) { normalized.push(item); }
    }
    Ok(normalized)
}
pub(super) fn tool_results(items: &[Value]) -> Result<Vec<(String, Value)>, ServiceError> {
    let mut results = Vec::new();
    for item in items {
        check_item(item)?;
        if matches!(
            item.get("type").and_then(Value::as_str),
            Some("function_call_output" | "custom_tool_call_output")
        ) {
            results.push((text(item, "call_id")?.to_owned(), item["output"].clone()));
        }
    }
    Ok(results)
}
#[cfg(test)]
pub(super) fn user_prompt(items: &[Value]) -> Result<String, ServiceError> {
    bounded_input(&Value::Array(items.to_vec()), "input.bytes", ACP_INPUT_BYTES)?;
    let mut parts = Vec::new();
    for item in items {
        check_item(item)?;
        if item["role"] == "user" {
            parts.extend(message_text(item)?);
        }
    }
    Ok(parts.join("\n"))
}

fn context_message(item: &Value) -> bool {
    item.get("type").is_none_or(|kind| kind == "message")
        && matches!(item["role"].as_str(), Some("developer" | "system"))
        && item.get("call_id").is_none()
}

// Codex can append environment and command-session updates after the user
// or the inline summary. Keep these in the prompt, but never skip a tool
// result or an assistant reply when locating the active instruction.
pub(super) fn current_user_index(items: &[Value]) -> Option<usize> {
    let i = items.iter().rposition(|item| !context_message(item))?;
    let item = &items[i];
    (item["role"] == "user"
        && item.get("type").is_none_or(|kind| kind == "message")
        && item.get("call_id").is_none()).then_some(i)
}

pub(super) fn fresh_user_turn(items: &[Value]) -> bool {
    current_user_index(items).is_some()
}

pub(super) fn user_delta(items: &[Value]) -> bool {
    current_user_index(items).is_some_and(|i| items[..i].iter().all(context_message))
}

// A plain question can stand on its own if Codex holds a retired response
// ID. A receipt, an assistant message or a reference to a tool cannot.
pub(super) fn standalone_question(body: &Value) -> bool {
    body["previous_response_id"].as_str().is_some_and(|id| id.starts_with("resp_wb_"))
        && (body["input"].is_string() || body["input"].as_array().is_some_and(|items| {
            if super::antigravity_acp::is_model(body) && items.iter().any(additional_tools) {
                // Ignore only declarations. An unmatched call or result can
                // never authorize abandoning a previous response reference.
                let mut turns = items.iter().filter(|item| !additional_tools(item) && !context_message(item));
                return turns.next().is_some_and(|item| user_delta(std::slice::from_ref(item)))
                    && turns.next().is_none();
            }
            user_delta(items) && items.iter().all(|item| item.get("call_id").is_none())
        }))
}

pub(super) fn recovery_turn(items: &[Value]) -> Option<(&[Value], &[Value])> {
    let earlier = &items[..current_user_index(items)?];
    if !earlier.iter().any(|item| {
        matches!(item["role"].as_str(), Some("user" | "assistant"))
            || item["type"] == "compaction"
    }) {
        return None;
    }
    // Environment and instruction frames immediately preceding the latest
    // request belong to this turn, even on a cold full-history replay.
    let start = earlier.iter().rposition(|v| !context_message(v)).map_or(0, |i| i + 1);
    Some(items.split_at(start))
}

pub(super) fn structured_output(body: &Value) -> bool {
    matches!(body.pointer("/text/format/type").and_then(Value::as_str), Some("json_object" | "json_schema"))
}

pub(super) fn validate_output_format(body: &Value) -> Result<(), ServiceError> {
    let format = &body["text"]["format"];
    match format["type"].as_str() {
        None | Some("text" | "json_object") => Ok(()),
        Some("json_schema") => check_schema(&format["schema"]),
        Some(_) => Err(invalid("Unsupported Responses text format")),
    }
}

pub(super) fn with_output_format(body: &Value, mut prompt: String) -> String {
    if structured_output(body) {
        prompt.push_str("\nReturn only the final JSON value, without markdown or explanation.");
        if let Some(schema) = body.pointer("/text/format/schema") {
            prompt.push_str("\nMatch this JSON Schema exactly.\n");
            prompt.push_str(&schema.to_string());
        } else {
            prompt.push_str(" Return a JSON object.");
        }
    }
    prompt
}

pub(super) fn check_structured_response(body: &Value, output: &mut [Value]) -> Result<(), ServiceError> {
    if !structured_output(body) {
        return Ok(());
    }
    let mismatch = || ServiceError::new(502, "acp_output_format_mismatch",
        "The ACP response did not match the requested JSON format");
    let message = output.iter_mut().rev()
        .find(|item| item["type"] == "message" && item["phase"] != "commentary")
        .ok_or_else(mismatch)?;
    let raw = message["content"][0]["text"].as_str().ok_or_else(mismatch)?.trim();
    let text = raw.strip_prefix("```json").or_else(|| raw.strip_prefix("```"))
        .and_then(|text| text.strip_suffix("```")).unwrap_or(raw).trim();
    let value: Value = serde_json::from_str(text).map_err(|_| mismatch())?;
    if let Some(schema) = body.pointer("/text/format/schema") {
        validate_schema(schema, &value).map_err(|_| mismatch())?;
    } else if !value.is_object() {
        return Err(mismatch());
    }
    message["content"][0]["text"] = json!(text);
    Ok(())
}

pub(super) fn response_document(response_id: &str, model: &str, mut items: Vec<Value>) -> Value {
    for (index, item) in items.iter_mut().enumerate() {
        if let Some(object) = item.as_object_mut() {
            if !object.contains_key("id") {
                let prefix = match object.get("type").and_then(Value::as_str) {
                    Some("function_call") => "fc",
                    Some("custom_tool_call") => "ctc",
                    _ => "msg",
                };
                object.insert(
                    "id".into(),
                    json!(format!(
                        "{prefix}_{}",
                        &digest(&json!([response_id, index]))[..32]
                    )),
                );
            }
            if object.get("type").and_then(Value::as_str) == Some("message") {
                if let Some(content) = object.get_mut("content").and_then(Value::as_array_mut) {
                    for part in content {
                        if let Some(part) = part.as_object_mut() {
                            if part.get("type").and_then(Value::as_str) == Some("output_text") {
                                part.entry("annotations").or_insert(json!([]));
                            }
                        }
                    }
                }
            }
            object.entry("status").or_insert(json!("completed"));
        }
    }
    json!({"id":response_id,"object":"response","created_at":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs(),"status":"completed","model":model,"output":items})
}
pub(super) fn response_events(document: &Value) -> Result<String, ServiceError> {
    text(document, "id")?;
    text(document, "model")?;
    if document["object"] != "response" || document["status"] != "completed" {
        return Err(invalid("Invalid completed response document"));
    }
    let items = document
        .get("output")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("Response output must be an array"))?;
    let image_bytes: usize = items.iter()
        .filter(|item| item["type"] == "image_generation_call")
        .filter_map(|item| item["result"].as_str())
        .map(str::len)
        .sum();
    if image_bytes > MAX_IMAGE_BYTES {
        return Err(limit("response.image_bytes", image_bytes, MAX_IMAGE_BYTES));
    }
    bounded_input(document, "response.bytes", MAX_BYTES + image_bytes)?;
    let wire_limit = MAX_EVENT_TEXT_BYTES + image_bytes * 2;
    let without = |value: &Value, key: &str| Value::Object(
        value.as_object().unwrap().iter()
            .filter(|(k, _)| *k != key)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    );
    let mut events = Vec::new();
    let mut created = without(document, "output");
    created["status"] = json!("in_progress");
    created["output"] = json!([]);
    created.as_object_mut().unwrap().remove("usage");
    events.push(json!({"type":"response.created","response":created}));
    let mut ids = BTreeSet::new();
    let mut call_ids = BTreeSet::new();
    for (index, item) in items.iter().enumerate() {
        let id = text(item, "id")?;
        if !ids.insert(id) || item["status"] != "completed" {
            return Err(invalid("Duplicate or incomplete response item"));
        }
        let mut added = if item["type"] == "image_generation_call" {
            without(item, "result")
        } else {
            item.clone()
        };
        added["status"] = json!("in_progress");
        match item.get("type").and_then(Value::as_str) {
            Some("reasoning") => {
                let part = &item["summary"][0];
                let content = part["text"].as_str().ok_or_else(|| invalid("Missing reasoning summary"))?;
                added["summary"] = json!([]);
                events.push(json!({"type":"response.output_item.added","output_index":index,"item":added}));
                events.push(json!({"type":"response.reasoning_summary_part.added","output_index":index,
                    "item_id":id,"summary_index":0,"part":{"type":"summary_text","text":""}}));
                events.push(json!({"type":"response.reasoning_summary_text.delta","output_index":index,
                    "item_id":id,"summary_index":0,"delta":content}));
                events.push(json!({"type":"response.reasoning_summary_text.done","output_index":index,
                    "item_id":id,"summary_index":0,"text":content}));
                events.push(json!({"type":"response.reasoning_summary_part.done","output_index":index,
                    "item_id":id,"summary_index":0,"part":part}));
            }
            Some("image_generation_call") => {
                events.push(json!({"type":"response.output_item.added","output_index":index,"item":added}));
                for stage in ["in_progress","generating","completed"] {
                    events.push(json!({"type":format!("response.image_generation_call.{stage}"),"item_id":id,"output_index":index}));
                }
            }
            Some("tool_search_call" | "web_search_call") => {
                added.as_object_mut().unwrap().remove("results");
                events.push(json!({"type":"response.output_item.added","output_index":index,"item":added}));
                if item["type"]=="web_search_call" {
                    for stage in ["in_progress","searching","completed"] {
                        events.push(json!({"type":format!("response.web_search_call.{stage}"),"item_id":id,"output_index":index}));
                    }
                }
            }
            Some("function_call" | "custom_tool_call") => {
                let call_id = text(item, "call_id")?;
                text(item, "name")?;
                if !call_ids.insert(call_id) {
                    return Err(invalid("Duplicate response call ID"));
                }
                let custom = item["type"] == "custom_tool_call";
                let field = if custom { "input" } else { "arguments" };
                let content = item
                    .get(field)
                    .and_then(Value::as_str)
                    .ok_or_else(|| invalid("Tool call payload must be text"))?;
                if !custom && !serde_json::from_str::<Value>(content).is_ok_and(|v| v.is_object()) {
                    return Err(invalid("Function arguments must encode an object"));
                }
                added[field] = json!("");
                events.push(
                    json!({"type":"response.output_item.added","output_index":index,"item":added}),
                );
                let prefix = if custom {
                    "response.custom_tool_call_input"
                } else {
                    "response.function_call_arguments"
                };
                events.push(json!({"type":format!("{prefix}.delta"),"item_id":id,"output_index":index,"delta":content}));
                let mut done =
                    json!({"type":format!("{prefix}.done"),"item_id":id,"output_index":index});
                done[field] = json!(content);
                events.push(done);
            }
            Some("message") => {
                if item["role"] != "assistant" {
                    return Err(invalid("Only assistant output messages are supported"));
                }
                let parts = item
                    .get("content")
                    .and_then(Value::as_array)
                    .ok_or_else(|| invalid("Output message content must be an array"))?;
                added["content"] = json!([]);
                events.push(
                    json!({"type":"response.output_item.added","output_index":index,"item":added}),
                );
                for (content_index, part) in parts.iter().enumerate() {
                    if part["type"] != "output_text" {
                        return Err(invalid("Only text output is supported"));
                    }
                    let text = part
                        .get("text")
                        .and_then(Value::as_str)
                        .ok_or_else(|| invalid("Output text must be a string"))?;
                    let mut empty = part.clone();
                    empty["text"] = json!("");
                    events.push(json!({"type":"response.content_part.added","item_id":id,"output_index":index,"content_index":content_index,"part":empty}));
                    events.push(json!({"type":"response.output_text.delta","item_id":id,"output_index":index,"content_index":content_index,"delta":text}));
                    events.push(json!({"type":"response.output_text.done","item_id":id,"output_index":index,"content_index":content_index,"text":text}));
                    events.push(json!({"type":"response.content_part.done","item_id":id,"output_index":index,"content_index":content_index,"part":part}));
                }
            }
            _ => return Err(invalid("Unsupported output item")),
        }
        events.push(json!({"type":"response.output_item.done","output_index":index}));
    }
    events.push(json!({"type":"response.completed"}));
    // Borrow the large payloads directly while encoding instead of copying
    // them into the event list and then allocating a String per SSE frame.
    #[derive(serde::Serialize)]
    struct Frame<'a> {
        #[serde(flatten)]
        fields: Value,
        sequence_number: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        item: Option<&'a Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        response: Option<&'a Value>,
    }
    let mut output = Vec::with_capacity(if image_bytes > MAX_BYTES { wire_limit } else { 0 });
    for (sequence_number, fields) in events.into_iter().enumerate() {
        let item = (fields["type"] == "response.output_item.done")
            .then(|| &items[fields["output_index"].as_u64().unwrap() as usize]);
        let response = (fields["type"] == "response.completed").then_some(document);
        let frame = Frame { fields, sequence_number, item, response };
        output.extend_from_slice(b"data: ");
        serde_json::to_writer(&mut output, &frame).map_err(|_| invalid("Invalid response event"))?;
        output.extend_from_slice(b"\n\n");
        if output.len() > wire_limit {
            return Err(limit("events.bytes", output.len(), wire_limit));
        }
    }
    String::from_utf8(output).map_err(|_| invalid("Invalid response event"))
}

#[cfg(test)]
mod client_input_tests {
    use super::*;

    #[test]
    fn acp_limits_distinguish_history_from_tools_and_report_only_measurements() {
        let history = json!({"model":"antigravity/gemini-4-neon","input":[
            {"type":"function_call_output","call_id":"c","output":"x".repeat(MAX_BYTES + 1)},
            {"role":"user","content":"next"}
        ]});
        let items = input_items(&history).unwrap();
        assert_eq!(user_prompt(&items).unwrap(), "next");
        let payload = json!({"private":"x".repeat(MAX_BYTES + 1)});
        let err = bounded(&payload).unwrap_err();
        assert_eq!((err.status, err.code), (400, LIMIT_CODE));
        assert_eq!(err.message, format!("ACP protocol limit exceeded: tool.bytes={} (maximum {MAX_BYTES})",
            super::super::request_metrics::json_bytes(&payload)));
        let nodes = Value::Array(vec![Value::Null; MAX_NODES]);
        let err = bounded(&nodes).unwrap_err();
        assert!(err.message.contains("nodes=32769 (maximum 32768)"));
        let schema = json!({"enum":[1,2,3]});
        let err = bounded_input(&schema, "schema.bytes", 2).unwrap_err();
        assert_eq!(err.message, "ACP protocol limit exceeded: schema.bytes=16 (maximum 2)");
    }

    fn assert_automation_turn(model: &str) {
        let text = "<heartbeat><instructions>probe</instructions></heartbeat>";
        let event = json!({"type":"function_call_output","namespace":"agent","name":"automation_run","output":text});
        let parse = |event: Value| input_items(&json!({"model":model,"input":[event]}));
        let items = parse(event.clone()).unwrap();
        assert!(user_delta(&items));
        assert_eq!(user_prompt(&items).unwrap(), text);
        assert!(tool_results(&items).unwrap().is_empty());
        for (field, value) in [
            ("type", "custom_tool_call_output"),
            ("namespace", "other"),
            ("name", "another"),
            ("output", "plain text"),
            ("output", "<heartbeat>unfinished"),
            ("call_id", ""),
        ] {
            let mut invalid = event.clone();
            invalid[field] = json!(value);
            assert!(parse(invalid).is_err());
        }
        let mut receipt = event.clone();
        receipt["call_id"] = json!("call_1");
        let call = json!({"type":"function_call","namespace":"agent","name":"automation_run",
            "call_id":"call_1","arguments":"{}"});
        let items = input_items(&json!({"model":model,"input":[call, receipt]})).unwrap();
        assert_eq!(items, vec![call, receipt]);
        assert!(!fresh_user_turn(&items));
        assert_eq!(tool_results(&items).unwrap()[0].0, "call_1");
    }

    fn assert_automation_history(model: &str) {
        let make = |s: &str| json!({"type":"function_call_output","namespace":"agent",
            "name":"automation_run","output":format!("<heartbeat>{s}</heartbeat>")});
        let items = input_items(&json!({"model":model,"input":[
            make("old"),{"role":"assistant","content":"finished"},make("interrupted"),
            {"role":"developer","content":"<heartbeat_instructions>old rules</heartbeat_instructions>"},
            make("new"),{"role":"developer","content":"new rules"}
        ]})).unwrap();
        assert_eq!(items.len(),4);
        let (history, turn) = recovery_turn(&items).unwrap();
        assert_eq!(history.len(),2);
        assert_eq!(user_prompt(turn).unwrap(), "<heartbeat>new</heartbeat>");
        assert_eq!(turn[1]["content"], "new rules");
    }

    #[test]
    fn antigravity_automation_preserves_turns_and_receipts() {
        assert_automation_turn("antigravity/fixture-model");
        assert_automation_history("antigravity/fixture-model");
    }

    #[test]
    fn workbuddy_automation_preserves_turns_and_receipts() {
        assert_automation_turn("workbuddy/fixture-model");
        assert_automation_history("workbuddy/fixture-model");
    }

    #[test]
    fn automation_without_an_acp_model_still_requires_a_call_id() {
        let event = json!({"type":"function_call_output","namespace":"agent",
            "name":"automation_run","output":"<heartbeat>probe</heartbeat>"});
        assert!(input_items(&json!({"model":"other/fixture-model","input":[event]})).is_err());
    }

    #[test]
    fn workbuddy_automation_manual_retry_keeps_unrelated_context() {
        let context = json!({"role":"developer","content":"environment"});
        let retry = json!({"role":"user","content":"manual retry"});
        let items = input_items(&json!({"model":"workbuddy/fixture-model","input":[
            {"type":"function_call_output","namespace":"agent","name":"automation_run",
             "output":"<heartbeat>interrupted</heartbeat>"},
            {"role":"developer","content":"<heartbeat_instructions>old rules</heartbeat_instructions>"},
            context, retry
        ]})).unwrap();
        assert_eq!(items, vec![context, retry]);
    }

    #[test]
    fn codex_delegation_preserves_user_history_and_real_tool_receipts() {
        let text = "<codex_delegation>\n<source_thread_id>thread</source_thread_id>\n<input>hello</input>\n</codex_delegation>";
        for model in ["antigravity/gemini-4-neon", "workbuddy/fixture-model"] {
            for (namespace, name) in ["codex_app", "codex_tui"].into_iter().flat_map(|ns| {
                ["create_thread", "send_message_to_thread"].map(|name| (ns, name))
            }) {
                let mut event = json!({"type":"function_call_output","namespace":namespace,
                    "name":name,"output":text});
                let items = input_items(&json!({"model":model,"input":[event]})).unwrap();
                assert!(user_delta(&items));
                assert_eq!(user_prompt(&items).unwrap(), text);
                assert!(tool_results(&items).unwrap().is_empty());

                let items = input_items(&json!({"model":model,"input":[event,
                    {"role":"assistant","content":"done"},{"role":"user","content":"follow up"}]})).unwrap();
                let (history, turn) = recovery_turn(&items).unwrap();
                assert_eq!(user_prompt(history).unwrap(), text);
                assert_eq!(user_prompt(turn).unwrap(), "follow up");

                event["call_id"] = json!("call_1");
                let call = json!({"type":"function_call","namespace":namespace,"name":name,
                    "call_id":"call_1","arguments":"{}"});
                let items = input_items(&json!({"model":model,"input":[call,event]})).unwrap();
                assert_eq!(items, vec![call, event]);
            }
        }
    }

    #[test]
    fn codex_delegation_rejects_other_or_malformed_unpaired_outputs() {
        let text = "<codex_delegation>task</codex_delegation>";
        let event = json!({"type":"function_call_output","namespace":"codex_app",
            "name":"create_thread","output":text});
        assert!(input_items(&json!({"model":"other/model","input":[event]})).is_err());
        for (field, value) in [
            ("type", "custom_tool_call_output"),
            ("namespace", "other"),
            ("name", "other"),
            ("output", "plain text"),
            ("output", "<codex_delegation>unfinished"),
            ("output", "<codex_delegation> </codex_delegation>"),
            ("output", "<codex_delegation>task</codex_delegation>extra"),
            ("call_id", ""),
        ] {
            let mut invalid = event.clone();
            invalid[field] = json!(value);
            assert!(input_items(&json!({"model":"antigravity/gemini-4-carbon","input":[invalid]})).is_err());
        }
    }

    #[test]
    fn codex_subagent_dispatch_and_followup_are_plain_user_turns() {
        let mut body = json!({"input":[{"type":"agent_message","author":"root","recipient":"worker",
            "content":[{"type":"input_text","text":"count"},{"type":"input_text","text":"again"}]}]});
        let items = input_items(&body).unwrap();
        assert!(fresh_user_turn(&items));
        assert_eq!(user_prompt(&items).unwrap(), "count\nagain");
        assert_eq!(items[0]["recipient"], "worker");
        assert_eq!(items[0]["role"], "user");
        body["input"][0]["content"][1] = json!({"type":"encrypted_content","encrypted_content":"opaque"});
        assert!(input_items(&body).is_err());
    }

    #[test]
    fn historical_encrypted_agent_messages_are_skipped_without_accepting_active_or_invalid_ones() {
        let opaque = json!({
            "type": "agent_message",
            "author": "/root/worker",
            "recipient": "/root",
            "content": [
                {"type": "input_text", "text": "Message Type: MESSAGE\nTask name: /root\nSender: /root/worker\nPayload:\n"},
                {"type": "encrypted_content", "encrypted_content": "opaque-ciphertext"}
            ]
        });
        let plain = json!({
            "type": "agent_message",
            "author": "/root/worker",
            "recipient": "/root",
            "content": [
                {"type": "input_text", "text": "Message Type: FINAL_ANSWER\nTask name: /root\nSender: /root/worker\nPayload:\ndone"}
            ]
        });
        let user = json!({"role": "user", "content": [{"type": "input_text", "text": "hi"}]});
        let assistant = json!({"role": "assistant", "content": [{"type": "output_text", "text": "ok"}]});
        let developer = json!({"role": "developer", "content": [{"type": "input_text", "text": "env"}]});
        let switch = json!({"role": "assistant", "phase": "commentary", "id": "msg_cockpit_switch_1", "content": [{"type": "output_text", "text": "[Cockpit] switched"}]});
        let tools = json!({"type": "additional_tools", "tools": []});
        let reasoning = json!({"type": "reasoning", "summary": []});
        let output = json!({"type": "function_call_output", "call_id": "c1", "output": "ok"});
        let compaction = json!({"type": "compaction", "encrypted_content": "compacted"});
        let heartbeat = json!({
            "type": "function_call_output",
            "namespace": "agent",
            "name": "automation_run",
            "output": "<heartbeat><instructions>probe</instructions></heartbeat>"
        });

        for model in ["antigravity/gemini-helium", "workbuddy/fixture-model"] {
            let body = json!({"model": model, "input": [opaque, plain, assistant, developer, user]});
            let items = input_items(&body).unwrap();
            assert_eq!(items.len(), 4);
            assert!(items.iter().all(|item| item["type"] != "agent_message"));
            assert!(!serde_json::to_string(&items).unwrap().contains("opaque-ciphertext"));
            assert_eq!(items[0]["role"], "user");
            assert_eq!(items[0]["author"], "/root/worker");
            assert_eq!(current_user_index(&items), Some(3));
            let (history, turn) = recovery_turn(&items).unwrap();
            assert_eq!(history.len(), 2);
            assert_eq!(turn.len(), 2);
        }

        assert_eq!(input_items(&json!({"input": [opaque, user]})).unwrap().len(), 1);
        assert_eq!(input_items(&json!({"input": [opaque, compaction]})).unwrap().len(), 1);
        assert_eq!(
            input_items(&json!({"model": "antigravity/gemini-helium", "input": [opaque, heartbeat]}))
                .unwrap()
                .len(),
            1
        );
        assert!(input_items(&json!({"model": "other/model", "input": [opaque, heartbeat]})).is_err());

        for active in [
            json!({"input": [user, opaque]}),
            json!({"input": [user, opaque, developer]}),
            json!({"input": [user, opaque, switch]}),
            json!({"input": [user, opaque, tools]}),
            json!({"input": [user, opaque, reasoning]}),
            json!({"input": [user, opaque, opaque]}),
            json!({"input": [user, opaque, output]}),
        ] {
            assert!(input_items(&active).is_err(), "expected rejection for {active}");
        }

        let mut with_call_id = opaque.clone();
        with_call_id["call_id"] = json!("call_1");
        let mut empty_cipher = opaque.clone();
        empty_cipher["content"][1]["encrypted_content"] = json!("");
        let mut non_string_cipher = opaque.clone();
        non_string_cipher["content"][1]["encrypted_content"] = json!(123);
        let mut extra_part = opaque.clone();
        extra_part["content"]
            .as_array_mut()
            .unwrap()
            .push(json!({"type": "input_image", "image_url": "https://example.com/a.png"}));
        for invalid_history in [with_call_id, empty_cipher, non_string_cipher, extra_part] {
            assert!(input_items(&json!({"input": [invalid_history, user]})).is_err());
        }
    }

    #[test]
    fn quoted_batch_ids_match_the_same_schema_at_approval_and_dispatch() {
        let tools = json!([{"type":"function","name":"sample_cards","parameters":{
            "type":"object","properties":{"batch":{"type":"integer","enum":[1,2,3]},
                "key":{"type":"string"}},"required":["batch"],"additionalProperties":false}}]);
        let catalog = ToolCatalog::from_tools(Some(&tools)).unwrap();
        let alias = catalog.delegate_definitions()[0]["id"].as_str().unwrap().to_owned();
        for (batch, valid) in [(json!("1"),true),(json!(2),true),(json!("01"),false),
            (json!("1.0"),false),(json!("4"),false),(json!("bad"),false)] {
            let input = json!({"batch":batch,"key":"007"});
            let raw = json!({"toolId":alias,"input":input});
            let permission = json!({"toolCall":{"_meta":{"codebuddy.ai/toolName":"DelegateTool"},"rawInput":raw}});
            assert_eq!(catalog.validate_permission(&ToolCatalog::default(), &mut Default::default(), &permission), valid);
            assert_eq!(catalog.valid_mcp_permission(&alias, &input), valid);
            let result = catalog.call_item(&raw, "call_batch");
            assert_eq!(result.is_ok(), valid);
            if let Ok(call) = result {
                let sent: Value = serde_json::from_str(call["arguments"].as_str().unwrap()).unwrap();
                assert_eq!(sent["key"], "007");
                assert!(sent["batch"].is_i64());
            }
        }
    }

    #[test]
    fn client_tool_constraints_are_checked_on_actual_arguments() {
        let schema = json!({"type":"object","properties":{
            "resumeFromRunId":{"type":"string","pattern":"^wf_[a-z0-9-]{6,}$"},
            "url":{"type":"string","format":"uri"}}});
        check_schema(&schema).unwrap();
        validate_schema(&schema,&json!({"resumeFromRunId":"wf_abc123","url":"https://example.org/docs"})).unwrap();
        assert!(validate_schema(&schema,&json!({"resumeFromRunId":"bad"})).is_err());
        assert!(validate_schema(&schema,&json!({"url":"relative"})).is_err());
        assert!(check_schema(&json!({"pattern":"["})).is_err());
    }
}

#[cfg(test)]
#[path = "acp_codex_tools_tests.rs"]
mod acp_codex_tools_tests;

#[test]
fn regression_delegate_long_description() {
    let description = "文".repeat(7286);
    let mut tools = serde_json::json!([{"type":"function","name":"exec","description":description,"parameters":{"type":"object","properties":{}}}]);
    assert!(ToolCatalog::from_tools(Some(&tools)).is_ok());
    tools[0]["description"] = Value::String("a".repeat(MAX_BYTES + 1));
    assert!(ToolCatalog::from_tools(Some(&tools)).is_err());
    tools[0]["description"] = Value::Bool(true);
    assert!(ToolCatalog::from_tools(Some(&tools)).is_err());
}
