//! MCP 服务配置的跨客户端读写与聚合。
//!
//! 支持的写入格式：
//! - JSON：顶层 `mcpServers` 对象（Claude Code / Claude Desktop / Cursor / Gemini /
//!   Antigravity / Kiro / Qoder / CodeBuddy 等）。
//! - TOML：Codex 的 `[mcp_servers.<id>]` 表。
//!
//! 所有写入都通过原子替换，并在已有配置损坏时只记录警告、拒绝覆盖用户原文件。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use toml_edit as toml;

use super::library::{ExtensionKind, ExtensionLibrary, TargetSyncError};

use super::config_file::Source;
#[path = "mcp_json.rs"]
mod native;
use native::{Config, Edit};

pub(super) fn local_disable(key: &str) -> bool {
    native::needs_local_copy(key)
}
use crate::modules::client_extensions::{discover_targets, ExtensionClientTarget};

/// 内置的 Cockpit Tools MCP 服务 ID。
pub const BUILTIN_MCP_SERVER_ID: &str = "cockpit-tools";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct McpServerSpec {
    /// `"stdio"` 或 `"http"`。
    pub transport: String,
    pub command: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub bearer_token_env_var: Option<String>,
    pub args: Vec<String>,
    pub url: Option<String>,
    pub env: BTreeMap<String, String>,
    pub headers: BTreeMap<String, String>,
    pub disabled: bool,
}

impl Default for McpServerSpec {
    fn default() -> Self {
        Self {
            transport: "stdio".to_string(),
            command: None,
            cwd: None,
            bearer_token_env_var: None,
            args: Vec::new(),
            url: None,
            env: BTreeMap::new(),
            headers: BTreeMap::new(),
            disabled: false,
        }
    }
}

impl McpServerSpec {
    fn core_equal(&self, other: &McpServerSpec) -> bool {
        self.transport == other.transport
            && self.command == other.command
            && self.args == other.args
            && self.cwd == other.cwd
            && self.bearer_token_env_var == other.bearer_token_env_var
            && self.url == other.url
            && self.env == other.env
            && self.headers == other.headers
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpTargetPlacement {
    pub target_id: String,
    pub enabled: bool,
    pub spec: McpServerSpec,
    pub matches_canonical: bool,
    #[serde(default)]
    pub pending_update: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedMcpEntry {
    pub server_id: String,
    pub is_builtin: bool,
    #[serde(default)]
    pub in_library: bool,
    pub builtin_available: bool,
    pub description: Option<String>,
    pub canonical_spec: McpServerSpec,
    pub has_variant_conflict: bool,
    pub placements: Vec<McpTargetPlacement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSnapshot {
    pub targets: Vec<ExtensionClientTarget>,
    pub entries: Vec<UnifiedMcpEntry>,
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sync_errors: Vec<TargetSyncError>,
    /// Only destinations written by this operation. Reads and library-only saves leave it empty.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub changed_target_ids: BTreeSet<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncMcpRequest {
    pub server_id: String,
    pub spec: McpServerSpec,
    pub target_ids: Vec<String>,
    #[serde(default)]
    pub from_library: bool,
    #[serde(default)]
    pub enable_only: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMcpLibraryRequest {
    pub server_id: String,
    pub spec: McpServerSpec,
    pub create: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleMcpTargetRequest {
    pub server_id: String,
    pub target_id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveMcpTargetsRequest {
    pub server_id: String,
    pub target_ids: Vec<String>,
}

/// 解析 Cockpit Tools CLI 的已安装可执行文件路径（与 desktop_cli 保持一致）。
pub(crate) fn default_cli_installed_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        return dirs::data_local_dir().map(|directory| {
            directory
                .join("Cockpit Tools")
                .join("bin")
                .join("cockpit-cli.exe")
        });
    }
    #[cfg(not(windows))]
    {
        return dirs::home_dir().map(|home| {
            home.join(".local")
                .join("share")
                .join("cockpit-tools")
                .join("bin")
                .join("cockpit-cli")
        });
    }
}

fn cockpit_profile_env() -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    for key in ["COCKPIT_TOOLS_PROFILE", "COCKPIT_TOOLS_DATA_DIR"] {
        if let Ok(value) = std::env::var(key) {
            if !value.is_empty() {
                env.insert(key.to_string(), value);
            }
        }
    }
    env
}

fn builtin_spec(installed_cli: Option<&Path>) -> McpServerSpec {
    McpServerSpec {
        transport: "stdio".to_string(),
        command: installed_cli.map(|path| path.to_string_lossy().into_owned()),
        cwd: None,
        bearer_token_env_var: None,
        args: vec!["mcp".to_string()],
        url: None,
        env: cockpit_profile_env(),
        headers: BTreeMap::new(),
        disabled: false,
    }
}

fn validate_server_id(server_id: &str) -> Result<(), String> {
    if server_id.is_empty() {
        return Err("MCP 服务 ID 不能为空".to_string());
    }
    if server_id != server_id.trim() {
        return Err("MCP 服务 ID 不能包含首尾空白".to_string());
    }
    if server_id.chars().any(|ch| ch.is_control() || ch == '\u{0}') {
        return Err("MCP 服务 ID 不能包含控制字符".to_string());
    }
    Ok(())
}

fn validate_spec(spec: &McpServerSpec) -> Result<(), String> {
    match spec.transport.as_str() {
        "stdio" => {
            if spec
                .command
                .as_deref()
                .map(|command| command.trim().is_empty())
                .unwrap_or(true)
            {
                return Err("stdio 类型的 MCP 服务必须提供 command".to_string());
            }
        }
        "http" | "sse" => {
            if spec
                .url
                .as_deref()
                .map(|url| url.trim().is_empty())
                .unwrap_or(true)
            {
                return Err("http 类型的 MCP 服务必须提供 url".to_string());
            }
        }
        other => {
            return Err(format!("不支持的 MCP 传输类型：{other}"));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 快照构建
// ---------------------------------------------------------------------------

pub fn build_snapshot() -> Result<McpSnapshot, String> {
    let (targets, warnings) = discover_targets();
    rebuild_snapshot(targets, warnings)
}

pub fn save_mcp_library(mut request: SaveMcpLibraryRequest) -> Result<McpSnapshot, String> {
    validate_server_id(&request.server_id)?;
    validate_spec(&request.spec)?;
    if request.server_id == BUILTIN_MCP_SERVER_ID {
        return Err("内置 MCP 配置由 Cockpit 管理".to_owned());
    }
    request.spec.disabled = false;
    super::with_extension_write_lock(|| {
        let mut library = ExtensionLibrary::load()?;
        if request.create && library.mcp.contains_key(&request.server_id) {
            return Err(format!("MCP ID 已存在：{}", request.server_id));
        }
        library.mcp.insert(request.server_id, request.spec);
        library.save()
    })?;
    build_snapshot()
}

pub fn remove_mcp_library(server_id: &str) -> Result<McpSnapshot, String> {
    super::with_extension_write_lock(|| {
        let mut library = ExtensionLibrary::load()?;
        if library.mcp.remove(server_id).is_some() {
            library.remove_entry(ExtensionKind::Mcp, server_id);
            library.save()?;
        }
        Ok(())
    })?;
    build_snapshot()
}

fn fingerprint(spec: &McpServerSpec) -> String {
    let mut spec = spec.clone();
    spec.disabled = false;
    // This struct consists only of strings, booleans and ordered string maps.
    let bytes = serde_json::to_vec(&spec).expect("serialize MCP server spec");
    format!("{:x}", Sha256::digest(&bytes))
}

fn merge_library(entries: &mut Vec<UnifiedMcpEntry>, library: &ExtensionLibrary) {
    let existing: BTreeMap<_, _> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.server_id.clone(), i))
        .collect();
    for (server_id, spec) in &library.mcp {
        if server_id == BUILTIN_MCP_SERVER_ID {
            continue;
        }
        let desired = fingerprint(spec);
        if let Some(entry) = existing.get(server_id).and_then(|i| entries.get_mut(*i)) {
            entry.in_library = true;
            entry.canonical_spec = spec.clone();
            for placement in &mut entry.placements {
                placement.matches_canonical = placement.spec.core_equal(spec);
                placement.pending_update = library.is_pending(
                    ExtensionKind::Mcp,
                    server_id,
                    &placement.target_id,
                    &fingerprint(&placement.spec),
                    &desired,
                );
            }
            entry.has_variant_conflict = entry
                .placements
                .iter()
                .any(|placement| !placement.matches_canonical && !placement.pending_update);
        } else {
            entries.push(UnifiedMcpEntry {
                server_id: server_id.clone(),
                is_builtin: false,
                in_library: true,
                builtin_available: true,
                description: None,
                canonical_spec: spec.clone(),
                has_variant_conflict: false,
                placements: Vec::new(),
            });
        }
    }
}

fn collect_entries(
    targets: &mut [ExtensionClientTarget],
    installed_cli: Option<&Path>,
    warnings: &mut Vec<String>,
) -> Vec<UnifiedMcpEntry> {
    let mut aggregated: BTreeMap<String, Vec<McpTargetPlacement>> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();

    for target in targets {
        if !target.supports_mcp {
            continue;
        }
        let servers = match read_target(target) {
            Ok(entries) => entries,
            Err(error) => {
                warnings.push(format!("{}: {error}", target.display_name));
                target.read_error = Some(error);
                continue;
            }
        };
        if !servers.is_empty() {
            target.detected = true;
        }
        for (server_id, spec) in servers {
            if !aggregated.contains_key(&server_id) {
                order.push(server_id.clone());
            }
            let placement = McpTargetPlacement {
                target_id: target.target_id.clone(),
                enabled: !spec.disabled,
                spec,
                matches_canonical: true,
                pending_update: false,
            };
            aggregated.entry(server_id).or_default().push(placement);
        }
    }

    let builtin_available = installed_cli.map(|path| path.is_file()).unwrap_or(false);
    let canonical_builtin = builtin_spec(installed_cli);

    let mut builtin_placements = aggregated.remove(BUILTIN_MCP_SERVER_ID).unwrap_or_default();
    for placement in builtin_placements.iter_mut() {
        placement.matches_canonical = placement.spec.core_equal(&canonical_builtin);
    }
    let builtin_conflict = builtin_placements
        .iter()
        .any(|placement| !placement.matches_canonical);

    let mut entries = vec![UnifiedMcpEntry {
        server_id: BUILTIN_MCP_SERVER_ID.to_string(),
        is_builtin: true,
        in_library: true,
        builtin_available,
        description: None,
        canonical_spec: canonical_builtin,
        has_variant_conflict: builtin_conflict,
        placements: builtin_placements,
    }];

    for server_id in order {
        if server_id == BUILTIN_MCP_SERVER_ID {
            continue;
        }
        let Some(mut placements) = aggregated.remove(&server_id) else {
            continue;
        };
        let canonical_spec = placements[0].spec.clone();
        for placement in placements.iter_mut() {
            placement.matches_canonical = placement.spec.core_equal(&canonical_spec);
        }
        let conflict = placements
            .iter()
            .any(|placement| !placement.matches_canonical);
        entries.push(UnifiedMcpEntry {
            server_id,
            is_builtin: false,
            in_library: false,
            builtin_available,
            description: None,
            canonical_spec,
            has_variant_conflict: conflict,
            placements,
        });
    }

    entries
}

// ---------------------------------------------------------------------------
// 读取
// ---------------------------------------------------------------------------

fn normalize_transport(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "stdio" | "process" | "local" => "stdio".to_string(),
        "http" | "streamable-http" | "streamable_http" => "http".to_string(),
        _ => raw.trim().to_string(),
    }
}

fn json_string_map(value: Option<&Value>) -> BTreeMap<String, String> {
    value
        .and_then(Value::as_object)
        .map(|object| {
            object
                .iter()
                .filter_map(|(key, value)| {
                    value.as_str().map(|text| (key.clone(), text.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn json_spec_from_value(value: &Value) -> McpServerSpec {
    let command = value
        .get("command")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let args = value
        .get("args")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let url = value
        .get("url")
        .or_else(|| value.get("serverUrl"))
        .or_else(|| value.get("httpUrl"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let env = json_string_map(value.get("env"));
    let headers = json_string_map(value.get("headers"));
    let disabled = value
        .get("disabled")
        .and_then(Value::as_bool)
        .or_else(|| {
            value
                .get("enabled")
                .and_then(Value::as_bool)
                .map(|enabled| !enabled)
        })
        .unwrap_or(false);
    let transport = value
        .get("transport")
        .or_else(|| value.get("type"))
        .and_then(Value::as_str)
        .map(normalize_transport)
        .unwrap_or_else(|| {
            if command.is_some() && url.is_none() {
                "stdio".to_string()
            } else {
                "http".to_string()
            }
        });
    McpServerSpec {
        transport,
        command,
        cwd: value.get("cwd").and_then(Value::as_str).map(str::to_owned),
        bearer_token_env_var: None,
        args,
        url,
        env,
        headers,
        disabled,
    }
}

fn toml_string_map(item: Option<&toml::Item>) -> BTreeMap<String, String> {
    item.and_then(|item| item.as_table_like())
        .map(|table| {
            table
                .iter()
                .filter_map(|(key, value)| {
                    value
                        .as_str()
                        .map(|text| (key.to_string(), text.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn toml_spec_from_item(item: &toml::Item) -> McpServerSpec {
    let Some(table) = item.as_table_like() else {
        return McpServerSpec::default();
    };
    let command = table
        .get("command")
        .and_then(|item| item.as_str())
        .map(str::to_owned);
    let args = table
        .get("args")
        .and_then(|item| item.as_array())
        .map(|array| {
            array
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let url = table
        .get("url")
        .and_then(|item| item.as_str())
        .map(str::to_owned);
    let env = toml_string_map(table.get("env"));
    let mut headers = toml_string_map(table.get("headers"));
    headers.extend(toml_string_map(table.get("http_headers")));
    let disabled = table
        .get("enabled")
        .and_then(|item| item.as_bool())
        .map(|enabled| !enabled)
        .or_else(|| table.get("disabled").and_then(|item| item.as_bool()))
        .unwrap_or(false);
    let transport = if url.is_some() { "http" } else { "stdio" }.to_string();
    McpServerSpec {
        transport,
        command,
        cwd: table
            .get("cwd")
            .and_then(toml::Item::as_str)
            .map(str::to_owned),
        bearer_token_env_var: table
            .get("bearer_token_env_var")
            .and_then(toml::Item::as_str)
            .map(str::to_owned),
        args,
        url,
        env,
        headers,
        disabled,
    }
}

fn read_target(target: &ExtensionClientTarget) -> Result<Vec<(String, McpServerSpec)>, String> {
    match target.mcp_format.as_deref() {
        Some("json") => Config::load(target)?.read(),
        Some("toml") => {
            let path = Path::new(target.mcp_config_path.as_deref().ok_or("MCP path")?);
            let mut warnings = vec![];
            let values = read_toml_servers(path, &mut warnings);
            if warnings.is_empty() {
                Ok(values.unwrap_or_default())
            } else {
                Err(warnings.join("\n"))
            }
        }
        _ => Err("MCP format".into()),
    }
}

fn read_toml_servers(
    path: &Path,
    warnings: &mut Vec<String>,
) -> Option<Vec<(String, McpServerSpec)>> {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(error) => {
            warnings.push(format!("读取 {} 失败：{error}", path.display()));
            return None;
        }
    };
    if content.trim().is_empty() {
        return Some(Vec::new());
    }
    let document: toml::Document = match content.parse::<toml::Document>() {
        Ok(document) => document,
        Err(error) => {
            warnings.push(format!("{}: TOML ({})", path.display(), error.message()));
            return None;
        }
    };
    let Some(servers) = document.get("mcp_servers") else {
        return Some(Vec::new());
    };
    let Some(table) = servers.as_table_like() else {
        warnings.push(format!(
            "{} 的 mcp_servers 字段不是表，已跳过读取",
            path.display()
        ));
        return Some(Vec::new());
    };
    Some(
        table
            .iter()
            .map(|(server_id, item)| (server_id.to_string(), toml_spec_from_item(item)))
            .collect(),
    )
}

// ---------------------------------------------------------------------------
// 写入：JSON
// ---------------------------------------------------------------------------

fn string_map_to_json_value(map: &BTreeMap<String, String>) -> Value {
    let mut object = Map::new();
    for (key, value) in map {
        object.insert(key.clone(), Value::String(value.clone()));
    }
    Value::Object(object)
}

fn apply_json_disabled(object: &mut Map<String, Value>, disabled: bool) {
    if disabled {
        object.insert("disabled".to_string(), Value::Bool(true));
        object.remove("enabled");
    } else {
        object.remove("disabled");
        if object.get("enabled").and_then(Value::as_bool) == Some(false) {
            object.remove("enabled");
        }
    }
}

fn apply_spec_to_json_object(object: &mut Map<String, Value>, spec: &McpServerSpec) {
    if let Some(cwd) = &spec.cwd {
        object.insert("cwd".into(), Value::String(cwd.clone()));
    } else {
        object.remove("cwd");
    }
    match &spec.command {
        Some(command) => {
            object.insert("command".to_string(), Value::String(command.clone()));
        }
        None => {
            object.remove("command");
        }
    }
    if spec.args.is_empty() {
        object.remove("args");
    } else {
        object.insert(
            "args".to_string(),
            Value::Array(
                spec.args
                    .iter()
                    .map(|arg| Value::String(arg.clone()))
                    .collect(),
            ),
        );
    }
    match &spec.url {
        Some(url) => {
            // 原位保留客户端原本使用的 URL 字段名（`serverUrl` / `httpUrl` / `url`），
            // 避免编辑既有配置时改变字段写法、导致客户端读不到地址。
            let target_key = if object.contains_key("url") {
                "url"
            } else if object.contains_key("serverUrl") {
                "serverUrl"
            } else if object.contains_key("httpUrl") {
                "httpUrl"
            } else {
                "url"
            };
            object.insert(target_key.to_string(), Value::String(url.clone()));
            for key in ["url", "serverUrl", "httpUrl"] {
                if key != target_key {
                    object.remove(key);
                }
            }
        }
        None => {
            object.remove("url");
            object.remove("serverUrl");
            object.remove("httpUrl");
        }
    }
    if spec.env.is_empty() {
        object.remove("env");
    } else {
        object.insert("env".to_string(), string_map_to_json_value(&spec.env));
    }
    if spec.headers.is_empty() {
        object.remove("headers");
    } else {
        object.insert(
            "headers".to_string(),
            string_map_to_json_value(&spec.headers),
        );
    }
    apply_json_disabled(object, spec.disabled);
}

fn read_toml_document(
    path: &Path,
    warnings: &mut Vec<String>,
) -> Result<Option<(Source, toml::Document)>, String> {
    let src = Source::load(path)?;
    match src.text().parse::<toml::Document>() {
        Ok(doc) => Ok(Some((src, doc))),
        Err(e) => {
            warnings.push(format!("{}: TOML ({})", path.display(), e.message()));
            Ok(None)
        }
    }
}

fn apply_toml_disabled(table: &mut toml::Table, disabled: bool) {
    if disabled {
        table["enabled"] = toml::Item::Value(toml::Value::from(false));
        table.remove("disabled");
    } else {
        if table.get("enabled").and_then(|item| item.as_bool()) == Some(false) {
            table.remove("enabled");
        }
        table.remove("disabled");
    }
}

fn apply_spec_to_toml_table(table: &mut toml::Table, spec: &McpServerSpec, grok: bool) {
    for (key, val) in [
        ("cwd", spec.cwd.as_deref()),
        ("bearer_token_env_var", spec.bearer_token_env_var.as_deref()),
    ] {
        if let Some(val) = val {
            table[key] = toml::value(val);
        } else {
            table.remove(key);
        }
    }
    match spec.command.as_deref() {
        Some(command) => {
            table["command"] = toml::Item::Value(toml::Value::from(command));
        }
        None => {
            table.remove("command");
        }
    }
    if spec.args.is_empty() {
        table.remove("args");
    } else {
        let mut array = toml::Array::new();
        for arg in &spec.args {
            array.push(arg.as_str());
        }
        table["args"] = toml::Item::Value(toml::Value::Array(array));
    }
    match spec.url.as_deref() {
        Some(url) => {
            table["url"] = toml::Item::Value(toml::Value::from(url));
        }
        None => {
            table.remove("url");
        }
    }
    if spec.env.is_empty() {
        table.remove("env");
    } else {
        let mut env_table = toml::Table::new();
        for (key, value) in &spec.env {
            env_table[key.as_str()] = toml::Item::Value(toml::Value::from(value.as_str()));
        }
        table["env"] = toml::Item::Table(env_table);
    }
    if spec.headers.is_empty() {
        table.remove("headers");
        table.remove("http_headers");
    } else {
        // Codex 原生字段是 `http_headers`；若已有配置使用通用 `headers`，则保留该写法。
        let target_key =
            if !grok && (table.get("http_headers").is_some() || table.get("headers").is_none()) {
                "http_headers"
            } else {
                "headers"
            };
        let other_key = if target_key == "http_headers" {
            "headers"
        } else {
            "http_headers"
        };
        let mut headers = toml::Table::new();
        for (name, value) in &spec.headers {
            headers[name.as_str()] = toml::Item::Value(toml::Value::from(value.as_str()));
        }
        table.remove(other_key);
        table[target_key] = toml::Item::Table(headers);
    }
    apply_toml_disabled(table, spec.disabled);
}

fn ensure_mcp_servers_table(document: &mut toml::Document) -> Option<&mut toml::Table> {
    if document.get("mcp_servers").is_none() {
        document["mcp_servers"] = toml::table();
    }
    document
        .get_mut("mcp_servers")
        .and_then(ensure_toml_server_table)
}

/// Codex 允许 `[mcp_servers]` 下使用内联表写法：
/// `foo = { command = "npx", args = ["-y", "bar"] }`。
///
/// 内联表不能直接 `as_table_mut()` 修改，因此写入前先把其中的所有键值对无损迁移为
/// 标准 `toml::Table` 并替换回原位置，再在标准表上执行后续更新/启停逻辑。
fn ensure_toml_server_table(item: &mut toml::Item) -> Option<&mut toml::Table> {
    if let Some(inline) = item.as_inline_table() {
        let mut table = toml::Table::new();
        for (key, value) in inline.iter() {
            table.insert(key, toml::Item::Value(value.clone()));
        }
        *item = toml::Item::Table(table);
    }
    item.as_table_mut()
}

fn upsert_toml_server(
    path: &Path,
    grok: bool,
    server_id: &str,
    spec: &McpServerSpec,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    let Some((source, mut document)) = read_toml_document(path, warnings)? else {
        return Ok(());
    };
    let Some(servers) = ensure_mcp_servers_table(&mut document) else {
        warnings.push(format!(
            "{} 的 mcp_servers 字段不是表，已拒绝写入",
            path.display()
        ));
        return Ok(());
    };
    match servers.get_mut(server_id) {
        None => {
            servers.insert(server_id, toml::table());
        }
        Some(item) if item.as_table().is_none() && item.as_inline_table().is_none() => {
            warnings.push(format!(
                "{} 的 mcp_servers.{server_id} 不是表，已拒绝写入",
                path.display()
            ));
            return Ok(());
        }
        Some(_) => {}
    }
    let Some(server) = servers
        .get_mut(server_id)
        .and_then(ensure_toml_server_table)
    else {
        warnings.push(format!(
            "{} 的 mcp_servers.{server_id} 不是表，已拒绝写入",
            path.display()
        ));
        return Ok(());
    };
    apply_spec_to_toml_table(server, spec, grok);
    let rendered = document.to_string();
    source.commit(&rendered)
}

fn toggle_toml_server(
    path: &Path,
    server_id: &str,
    enabled: bool,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    let Some((source, mut document)) = read_toml_document(path, warnings)? else {
        return Ok(());
    };
    let server = document
        .get_mut("mcp_servers")
        .and_then(ensure_toml_server_table)
        .and_then(|servers| servers.get_mut(server_id))
        .and_then(ensure_toml_server_table);
    let Some(server) = server else {
        warnings.push(format!("{} 中未找到 MCP 服务 {server_id}", path.display()));
        return Ok(());
    };
    apply_toml_disabled(server, !enabled);
    let rendered = document.to_string();
    source.commit(&rendered)
}

fn remove_toml_server(
    path: &Path,
    server_id: &str,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    let Some((source, mut document)) = read_toml_document(path, warnings)? else {
        return Ok(());
    };
    let Some(servers) = document
        .get_mut("mcp_servers")
        .and_then(ensure_toml_server_table)
    else {
        warnings.push(format!("{} 中未找到 mcp_servers 配置", path.display()));
        return Ok(());
    };
    if servers.remove(server_id).is_none() {
        warnings.push(format!("{} 中未找到 MCP 服务 {server_id}", path.display()));
        return Ok(());
    }
    let rendered = document.to_string();
    source.commit(&rendered)
}

// ---------------------------------------------------------------------------
// 命令核心
// ---------------------------------------------------------------------------

fn find_target<'a>(
    targets: &'a [ExtensionClientTarget],
    target_id: &str,
) -> Option<&'a ExtensionClientTarget> {
    targets.iter().find(|target| target.target_id == target_id)
}

pub fn sync_mcp(requests: Vec<SyncMcpRequest>) -> Result<McpSnapshot, String> {
    let (targets, warnings) = discover_targets();
    let mut errors = Vec::new();
    let mut changed = BTreeSet::new();
    for request in requests {
        match sync_mcp_to_targets(&request, &targets, &mut Vec::new(), &mut changed) {
            Ok(failures) => errors.extend(failures.into_iter().map(|mut e| {
                e.message = format!("{}: {}", request.server_id, e.message);
                e
            })),
            Err(e) => errors.push(TargetSyncError {
                target_id: request.server_id,
                message: e,
            }),
        }
    }
    let mut snapshot = rebuild_snapshot(targets, warnings)?;
    snapshot.sync_errors = errors;
    snapshot.changed_target_ids = changed;
    Ok(snapshot)
}

fn deploy_mcp_target(
    target: &ExtensionClientTarget,
    request: &SyncMcpRequest,
    spec: &McpServerSpec,
) -> Result<bool, String> {
    let mut desired = spec.clone();
    if let Some((_, old)) = read_target(target)?
        .into_iter()
        .find(|(id, _)| id == &request.server_id)
    {
        if request.enable_only {
            if old.disabled {
                edit_target(target, &request.server_id, Edit::Set(true))?;
            }
            return Ok(old.disabled);
        }
        desired.disabled = old.disabled;
    } else {
        desired.disabled = false;
    }
    validate_spec(&desired)?;
    edit_target(target, &request.server_id, Edit::Write(&desired))?;
    Ok(true)
}

fn edit_target(target: &ExtensionClientTarget, id: &str, edit: Edit<'_>) -> Result<(), String> {
    if !target.supports_mcp || target.mcp_read_only {
        return Err("MCP: read-only".into());
    }
    let path = Path::new(target.mcp_config_path.as_deref().ok_or("MCP path")?);
    let mut warnings = vec![];
    match target.mcp_format.as_deref() {
        Some("toml") => match edit {
            Edit::Write(spec) => {
                if spec.transport == "sse" {
                    return Err(format!("{}: SSE", target.display_name));
                }
                upsert_toml_server(path, target.platform_key == "grok", id, spec, &mut warnings)?
            }
            Edit::Set(enabled) => toggle_toml_server(path, id, enabled, &mut warnings)?,
            Edit::Remove => remove_toml_server(path, id, &mut warnings)?,
        },
        Some("json") => {
            if let Edit::Write(spec) = &edit {
                if spec.bearer_token_env_var.is_some() {
                    return Err(format!("{}: bearer_token_env_var", target.display_name));
                }
            }
            Config::load(target)?.edit(id, edit)?
        }
        _ => return Err("MCP format".into()),
    }
    if !warnings.is_empty() {
        return Err(warnings.join("\n"));
    }
    let after = read_target(target)?
        .into_iter()
        .find(|(name, _)| name == id)
        .map(|(_, spec)| spec);
    let valid = match edit {
        Edit::Set(on) => after.is_some_and(|spec| spec.disabled != on),
        Edit::Write(spec) => after.as_ref() == Some(spec),
        Edit::Remove => after.is_none(),
    };
    if valid {
        Ok(())
    } else {
        Err(format!("{}: MCP {id} read-back mismatch", path.display()))
    }
}

/// A failed write leaves the other selected targets eligible to sync.
pub(crate) fn sync_mcp_to_targets(
    request: &SyncMcpRequest,
    targets: &[ExtensionClientTarget],
    warnings: &mut Vec<String>,
    changed: &mut BTreeSet<String>,
) -> Result<Vec<TargetSyncError>, String> {
    validate_server_id(&request.server_id)?;
    super::with_extension_write_lock(|| {
        let mut library = request
            .from_library
            .then(ExtensionLibrary::load)
            .transpose()?;
        let spec = match &library {
            Some(library) if request.server_id != BUILTIN_MCP_SERVER_ID => library
                .mcp
                .get(&request.server_id)
                .cloned()
                .ok_or_else(|| "MCP 已从 Cockpit 库移除".to_owned())?,
            _ => request.spec.clone(),
        };
        let synced_fingerprint = fingerprint(&spec);
        let mut errors = Vec::new();
        let mut any_synced = false;
        let mut seen = std::collections::HashSet::new();
        for target_id in &request.target_ids {
            if !seen.insert(target_id) {
                continue;
            }
            let result = find_target(targets, target_id)
                .ok_or_else(|| format!("未找到客户端目标：{target_id}"))
                .and_then(|target| deploy_mcp_target(target, request, &spec));
            match result {
                Ok(written) => {
                    if written {
                        changed.insert(target_id.clone());
                    }
                    if let Some(library) = &mut library {
                        // Enabling a target must keep its local credentials and version.
                        if request.enable_only
                            && !find_target(targets, target_id)
                                .and_then(|target| read_target(target).ok())
                                .is_some_and(|list| {
                                    list.iter().any(|(id, s)| {
                                        id == &request.server_id && s.core_equal(&spec)
                                    })
                                })
                        {
                            continue;
                        }
                        library.record(
                            ExtensionKind::Mcp,
                            &request.server_id,
                            target_id,
                            &synced_fingerprint,
                        );
                        any_synced = true;
                    }
                }
                Err(message) => {
                    warnings.push(message.clone());
                    errors.push(TargetSyncError {
                        target_id: target_id.clone(),
                        message,
                    });
                }
            }
        }
        if let Some(library) = library.filter(|_| any_synced) {
            library.save()?;
        }
        Ok(errors)
    })
}

pub fn toggle_mcp(request: ToggleMcpTargetRequest) -> Result<McpSnapshot, String> {
    validate_server_id(&request.server_id)?;
    let (targets, mut warnings) = discover_targets();
    toggle_mcp_for_targets(&request, &targets, &mut warnings)?;
    let mut snapshot = rebuild_snapshot(targets, warnings)?;
    snapshot.changed_target_ids.insert(request.target_id);
    Ok(snapshot)
}

/// 启停入口的写阶段（带进程内写互斥，测试可直接注入目标）。
pub(crate) fn toggle_mcp_for_targets(
    request: &ToggleMcpTargetRequest,
    targets: &[ExtensionClientTarget],
    _warnings: &mut Vec<String>,
) -> Result<(), String> {
    validate_server_id(&request.server_id)?;
    crate::modules::client_extensions::with_extension_write_lock(|| {
        let target =
            find_target(targets, &request.target_id).ok_or_else(|| request.target_id.clone())?;
        edit_target(target, &request.server_id, Edit::Set(request.enabled))
    })
}

pub fn remove_mcp(request: RemoveMcpTargetsRequest) -> Result<McpSnapshot, String> {
    validate_server_id(&request.server_id)?;
    let (targets, warnings) = discover_targets();
    let mut errors = vec![];
    let mut changed = BTreeSet::new();
    super::with_extension_write_lock(|| {
        for id in &request.target_ids {
            let result = find_target(&targets, id)
                .ok_or_else(|| id.clone())
                .and_then(|target| edit_target(target, &request.server_id, Edit::Remove));
            if let Err(message) = result {
                errors.push(TargetSyncError {
                    target_id: id.clone(),
                    message,
                });
            } else {
                changed.insert(id.clone());
            }
        }
        Ok(())
    })?;
    let mut snapshot = rebuild_snapshot(targets, warnings)?;
    snapshot.sync_errors = errors;
    snapshot.changed_target_ids = changed;
    Ok(snapshot)
}

fn rebuild_snapshot(
    mut targets: Vec<ExtensionClientTarget>,
    mut warnings: Vec<String>,
) -> Result<McpSnapshot, String> {
    let installed = default_cli_installed_path();
    let mut entries = collect_entries(&mut targets, installed.as_deref(), &mut warnings);
    merge_library(&mut entries, &ExtensionLibrary::load()?);
    Ok(McpSnapshot {
        targets,
        entries,
        warnings,
        sync_errors: Vec::new(),
        changed_target_ids: BTreeSet::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json_target(target_id: &str, path: &Path) -> ExtensionClientTarget {
        ExtensionClientTarget {
            target_id: target_id.to_string(),
            platform_key: "test".to_string(),
            display_name: target_id.to_string(),
            is_instance: false,
            is_default_instance: false,
            detected: true,
            read_error: None,
            supports_mcp: true,
            mcp_read_only: false,
            mcp_local_disable: false,
            mcp_config_path: Some(path.to_string_lossy().into_owned()),
            mcp_format: Some("json".to_string()),
            supports_skills: false,
            skills_read_only: false,
            skills_dir_path: None,
            resolved_skills_dir_path: None,
            shared_skills_group_key: None,
            shared_skills_target_ids: Vec::new(),
            reads_agent_skills: false,
        }
    }

    fn toml_target(target_id: &str, path: &Path) -> ExtensionClientTarget {
        let mut target = json_target(target_id, path);
        target.mcp_format = Some("toml".to_string());
        target
    }

    fn read_json(path: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    fn read_toml(path: &Path) -> toml::Document {
        fs::read_to_string(path).unwrap().parse().unwrap()
    }

    fn stdio_spec() -> McpServerSpec {
        McpServerSpec {
            transport: "stdio".to_string(),
            command: Some("cockpit-cli".to_string()),
            cwd: None,
            bearer_token_env_var: None,
            args: vec!["mcp".to_string()],
            url: None,
            env: BTreeMap::from([("PROFILE".to_string(), "dev".to_string())]),
            headers: BTreeMap::new(),
            disabled: false,
        }
    }

    #[test]
    fn library_mcp_keeps_uninstalled_entries_and_compares_current_installations() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("first.json");
        let targets = [json_target("first", &path)];
        let mut library = ExtensionLibrary::default();
        let previous = stdio_spec();
        library.mcp.insert("fixture".to_owned(), previous.clone());
        let mut entries = collect_entries(&mut targets.clone(), None, &mut Vec::new());
        merge_library(&mut entries, &library);
        assert!(entries[1].in_library);
        assert!(entries[1].placements.is_empty());

        let request = SyncMcpRequest {
            server_id: "fixture".into(),
            spec: previous.clone(),
            target_ids: vec!["first".into()],
            from_library: true,
            enable_only: false,
        };
        deploy_mcp_target(&targets[0], &request, &previous).unwrap();
        library.record(
            ExtensionKind::Mcp,
            "fixture",
            "first",
            &fingerprint(&previous),
        );
        library.mcp.get_mut("fixture").unwrap().command = Some("updated".to_owned());

        let mut entries = collect_entries(&mut targets.clone(), None, &mut Vec::new());
        merge_library(&mut entries, &library);
        assert!(entries[1].placements[0].pending_update);
        assert!(!entries[1].has_variant_conflict);
        let mut local = previous;
        local.command = Some("client edit".to_owned());
        deploy_mcp_target(&targets[0], &request, &local).unwrap();
        let mut entries = collect_entries(&mut targets.clone(), None, &mut Vec::new());
        merge_library(&mut entries, &library);
        assert!(!entries[1].placements[0].pending_update);
        assert!(entries[1].has_variant_conflict);
    }

    #[test]
    fn mcp_sync_reports_only_the_failing_target_and_continues() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad.json");
        let good = dir.path().join("good.json");
        fs::write(&bad, "{ broken").unwrap();
        let targets = [json_target("bad", &bad), json_target("good", &good)];
        let request = SyncMcpRequest {
            server_id: "fixture".into(),
            spec: stdio_spec(),
            target_ids: vec!["bad".into(), "good".into()],
            from_library: false,
            enable_only: false,
        };
        let mut changed = BTreeSet::new();
        let errors =
            sync_mcp_to_targets(&request, &targets, &mut Vec::new(), &mut changed).unwrap();
        assert_eq!(changed, BTreeSet::from(["good".to_owned()]));
        changed.clear();
        let enable = SyncMcpRequest {
            enable_only: true,
            ..request.clone()
        };
        sync_mcp_to_targets(&enable, &targets, &mut Vec::new(), &mut changed).unwrap();
        assert!(changed.is_empty());
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].target_id, "bad");
        assert_eq!(fs::read_to_string(&bad).unwrap(), "{ broken");
        assert_eq!(
            read_json(&good)["mcpServers"]["fixture"]["command"],
            "cockpit-cli"
        );
    }

    #[test]
    fn json_upsert_toggle_remove_preserves_unrelated_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".claude.json");
        fs::write(
            &path,
            "{\n  \"numStartups\": 7,\n  \"projects\": { \"/work\": { \"allowedTools\": [] } },\n  \"mcpServers\": { \"existing\": { \"command\": \"old\", \"args\": [\"x\"], \"timeout\": 30 } }\n}",
        )
        .unwrap();

        let spec = stdio_spec();
        Config::load(&json_target("fixture", &path))
            .and_then(|c| c.edit("test-server", Edit::Write(&spec)))
            .unwrap();

        let value = read_json(&path);
        assert_eq!(value["numStartups"], serde_json::json!(7));
        assert_eq!(
            value["projects"]["/work"]["allowedTools"],
            serde_json::json!([])
        );
        assert_eq!(value["mcpServers"]["existing"]["command"], "old");
        assert_eq!(value["mcpServers"]["existing"]["timeout"], 30);
        assert_eq!(value["mcpServers"]["test-server"]["command"], "cockpit-cli");
        assert_eq!(value["mcpServers"]["test-server"]["args"][0], "mcp");
        assert_eq!(value["mcpServers"]["test-server"]["env"]["PROFILE"], "dev");

        Config::load(&json_target("fixture", &path))
            .unwrap()
            .edit("test-server", Edit::Set(false))
            .unwrap();
        let value = read_json(&path);
        assert_eq!(value["mcpServers"]["test-server"]["disabled"], true);
        assert_eq!(value["numStartups"], serde_json::json!(7));

        Config::load(&json_target("fixture", &path))
            .unwrap()
            .edit("test-server", Edit::Set(true))
            .unwrap();
        let value = read_json(&path);
        assert!(value["mcpServers"]["test-server"].get("disabled").is_none());

        Config::load(&json_target("fixture", &path))
            .unwrap()
            .edit("test-server", Edit::Remove)
            .unwrap();
        let value = read_json(&path);
        assert!(value["mcpServers"].get("test-server").is_none());
        assert_eq!(value["mcpServers"]["existing"]["command"], "old");
        assert_eq!(value["mcpServers"]["existing"]["timeout"], 30);
        assert_eq!(value["numStartups"], serde_json::json!(7));
    }

    #[test]
    fn toml_upsert_toggle_remove_preserves_other_tables() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(
            &path,
            "[projects.demo]\ntrust_level = \"trusted\"\n\n[mcp_servers.existing]\ncommand = \"old\"\nargs = [\"a\"]\nstartup_timeout_sec = 12\n",
        )
        .unwrap();

        let spec = McpServerSpec {
            transport: "http".to_string(),
            command: None,
            cwd: None,
            bearer_token_env_var: None,
            args: Vec::new(),
            url: Some("https://example.com/mcp".to_string()),
            env: BTreeMap::new(),
            headers: BTreeMap::from([("X-Test".to_string(), "1".to_string())]),
            disabled: false,
        };
        let mut warnings = Vec::new();
        upsert_toml_server(&path, false, "remote", &spec, &mut warnings).unwrap();
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

        let document = read_toml(&path);
        assert_eq!(
            document["projects"]["demo"]["trust_level"].as_str(),
            Some("trusted")
        );
        assert_eq!(
            document["mcp_servers"]["existing"]["command"].as_str(),
            Some("old")
        );
        assert_eq!(
            document["mcp_servers"]["existing"]["startup_timeout_sec"].as_integer(),
            Some(12)
        );
        assert_eq!(
            document["mcp_servers"]["remote"]["url"].as_str(),
            Some("https://example.com/mcp")
        );
        assert_eq!(
            document["mcp_servers"]["remote"]["http_headers"]["X-Test"].as_str(),
            Some("1")
        );

        toggle_toml_server(&path, "remote", false, &mut warnings).unwrap();
        let document = read_toml(&path);
        assert_eq!(
            document["mcp_servers"]["remote"]["enabled"].as_bool(),
            Some(false)
        );
        assert_eq!(
            document["projects"]["demo"]["trust_level"].as_str(),
            Some("trusted")
        );

        toggle_toml_server(&path, "remote", true, &mut warnings).unwrap();
        let document = read_toml(&path);
        let remote = document["mcp_servers"]["remote"].as_table().unwrap();
        assert!(remote.get("enabled").is_none());

        remove_toml_server(&path, "remote", &mut warnings).unwrap();
        let document = read_toml(&path);
        assert!(document["mcp_servers"]
            .as_table()
            .unwrap()
            .get("remote")
            .is_none());
        assert_eq!(
            document["mcp_servers"]["existing"]["command"].as_str(),
            Some("old")
        );
        assert_eq!(
            document["projects"]["demo"]["trust_level"].as_str(),
            Some("trusted")
        );
    }

    #[test]
    fn detects_variant_conflicts_across_targets() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.json");
        let second = dir.path().join("second.json");
        fs::write(
            &first,
            r#"{"mcpServers":{"shared":{"command":"cmd","args":["x"]}}}"#,
        )
        .unwrap();
        fs::write(
            &second,
            r#"{"mcpServers":{"shared":{"command":"cmd","args":["y"]}}}"#,
        )
        .unwrap();

        let targets = vec![json_target("t1", &first), json_target("t2", &second)];
        let mut warnings = Vec::new();
        let entries = collect_entries(&mut targets.clone(), None, &mut warnings);
        assert_eq!(entries[0].server_id, BUILTIN_MCP_SERVER_ID);
        let shared = entries
            .iter()
            .find(|entry| entry.server_id == "shared")
            .unwrap();
        assert!(shared.has_variant_conflict);
        assert_eq!(shared.placements.len(), 2);
        assert!(shared.placements[0].matches_canonical);
        assert!(!shared.placements[1].matches_canonical);
        assert_eq!(shared.canonical_spec.args, vec!["x".to_string()]);

        fs::write(
            &second,
            r#"{"mcpServers":{"shared":{"command":"cmd","args":["x"]}}}"#,
        )
        .unwrap();
        let mut warnings = Vec::new();
        let entries = collect_entries(&mut targets.clone(), None, &mut warnings);
        let shared = entries
            .iter()
            .find(|entry| entry.server_id == "shared")
            .unwrap();
        assert!(!shared.has_variant_conflict);
        assert!(shared.placements.iter().all(|p| p.matches_canonical));
    }

    #[test]
    fn reads_codex_toml_servers_into_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(
            &path,
            "[mcp_servers.local]\ncommand = \"run\"\nargs = [\"a\"]\n\n[mcp_servers.remote]\nurl = \"https://example.com/mcp\"\nhttp_headers = { Authorization = \"Bearer t\" }\nenabled = false\n",
        )
        .unwrap();

        let targets = vec![toml_target("codex:__default__", &path)];
        let mut warnings = Vec::new();
        let entries = collect_entries(&mut targets.clone(), None, &mut warnings);
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

        let remote = entries
            .iter()
            .find(|entry| entry.server_id == "remote")
            .unwrap();
        assert_eq!(remote.canonical_spec.transport, "http");
        assert_eq!(
            remote
                .canonical_spec
                .headers
                .get("Authorization")
                .map(String::as_str),
            Some("Bearer t")
        );
        assert!(!remote.placements[0].enabled);

        let local = entries
            .iter()
            .find(|entry| entry.server_id == "local")
            .unwrap();
        assert_eq!(local.canonical_spec.transport, "stdio");
        assert_eq!(local.canonical_spec.args, vec!["a".to_string()]);
    }

    #[test]
    fn corrupt_configs_warn_and_are_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let json_path = dir.path().join("broken.json");
        fs::write(&json_path, "{ not json").unwrap();
        let spec = stdio_spec();

        assert!(Config::load(&json_target("fixture", &json_path)).is_err());
        assert_eq!(fs::read_to_string(&json_path).unwrap(), "{ not json");

        let toml_path = dir.path().join("broken.toml");
        fs::write(&toml_path, "[broken\n").unwrap();
        let mut warnings = Vec::new();
        upsert_toml_server(&toml_path, false, "server", &spec, &mut warnings).unwrap();
        assert!(!warnings.is_empty());
        assert_eq!(fs::read_to_string(&toml_path).unwrap(), "[broken\n");
    }

    #[test]
    fn rejects_invalid_server_ids_and_specs() {
        assert!(validate_server_id("").is_err());
        assert!(validate_server_id("bad\nid").is_err());
        assert!(validate_server_id("ok-id").is_ok());

        let mut spec = stdio_spec();
        spec.command = None;
        assert!(validate_spec(&spec).is_err());

        let mut spec = stdio_spec();
        spec.transport = "http".to_string();
        assert!(validate_spec(&spec).is_err());
    }

    #[test]
    fn builtin_entry_uses_installed_cli_path() {
        let dir = tempfile::tempdir().unwrap();
        let cli = dir.path().join("cockpit-cli");
        fs::write(&cli, b"binary").unwrap();
        let targets: Vec<ExtensionClientTarget> = Vec::new();
        let mut warnings = Vec::new();
        let entries = collect_entries(&mut targets.clone(), Some(&cli), &mut warnings);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].server_id, BUILTIN_MCP_SERVER_ID);
        assert!(entries[0].is_builtin);
        assert!(entries[0].builtin_available);
        assert_eq!(
            entries[0].canonical_spec.command.as_deref(),
            Some(cli.to_string_lossy().as_ref())
        );
        assert_eq!(entries[0].canonical_spec.args, vec!["mcp".to_string()]);
    }

    #[test]
    fn json_preserves_existing_url_field_name_on_update() {
        let dir = tempfile::tempdir().unwrap();

        // 已有配置使用 `serverUrl`（Windsurf / Antigravity 常见写法）。
        let server_url_path = dir.path().join("server_url.json");
        fs::write(
            &server_url_path,
            r#"{"mcpServers":{"windsurf-server":{"serverUrl":"https://old.example.com/mcp","headers":{"X-Test":"1"}}}}"#,
        )
        .unwrap();
        let spec = McpServerSpec {
            transport: "http".to_string(),
            command: None,
            cwd: None,
            bearer_token_env_var: None,
            args: Vec::new(),
            url: Some("https://new.example.com/mcp".to_string()),
            env: BTreeMap::new(),
            headers: BTreeMap::from([("X-Test".to_string(), "1".to_string())]),
            disabled: false,
        };
        Config::load(&json_target("fixture", &server_url_path))
            .and_then(|c| c.edit("windsurf-server", Edit::Write(&spec)))
            .unwrap();
        let value = read_json(&server_url_path);
        let entry = &value["mcpServers"]["windsurf-server"];
        assert_eq!(entry["serverUrl"], "https://new.example.com/mcp");
        assert!(entry.get("url").is_none(), "must not add `url`");
        assert!(entry.get("httpUrl").is_none(), "must not add `httpUrl`");
        assert_eq!(entry["headers"]["X-Test"], "1");

        // 已有配置使用 `httpUrl`。
        let http_url_path = dir.path().join("http_url.json");
        fs::write(
            &http_url_path,
            r#"{"mcpServers":{"legacy":{"httpUrl":"https://old.example.com/mcp"}}}"#,
        )
        .unwrap();
        Config::load(&json_target("fixture", &http_url_path))
            .and_then(|c| c.edit("legacy", Edit::Write(&spec)))
            .unwrap();
        let value = read_json(&http_url_path);
        let entry = &value["mcpServers"]["legacy"];
        assert_eq!(entry["httpUrl"], "https://new.example.com/mcp");
        assert!(entry.get("url").is_none());
        assert!(entry.get("serverUrl").is_none());

        // 原配置使用 `url` 时保持 `url`。
        let url_path = dir.path().join("url.json");
        fs::write(
            &url_path,
            r#"{"mcpServers":{"plain":{"url":"https://old.example.com/mcp"}}}"#,
        )
        .unwrap();
        Config::load(&json_target("fixture", &url_path))
            .and_then(|c| c.edit("plain", Edit::Write(&spec)))
            .unwrap();
        let value = read_json(&url_path);
        let entry = &value["mcpServers"]["plain"];
        assert_eq!(entry["url"], "https://new.example.com/mcp");
        assert!(entry.get("serverUrl").is_none());

        // 清空 url 时三种写法都被移除。
        let mut cleared = spec.clone();
        cleared.url = None;
        Config::load(&json_target("fixture", &server_url_path))
            .and_then(|c| c.edit("windsurf-server", Edit::Write(&cleared)))
            .unwrap();
        let value = read_json(&server_url_path);
        let entry = &value["mcpServers"]["windsurf-server"];
        assert!(entry.get("url").is_none());
        assert!(entry.get("serverUrl").is_none());
        assert!(entry.get("httpUrl").is_none());
    }

    #[test]
    fn codex_toml_inline_table_supports_read_toggle_and_upsert() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(
            &path,
            "[mcp_servers]\nfoo = { command = \"npx\", args = [\"-y\", \"bar\"], env = { TOKEN = \"t\" } }\n",
        )
        .unwrap();

        let mut warnings = Vec::new();
        let servers = read_toml_servers(&path, &mut warnings).unwrap();
        let foo = servers
            .iter()
            .find(|(server_id, _)| server_id == "foo")
            .map(|(_, spec)| spec.clone())
            .expect("inline table should be readable");
        assert_eq!(foo.command.as_deref(), Some("npx"));
        assert_eq!(foo.args, vec!["-y".to_string(), "bar".to_string()]);
        assert_eq!(foo.env.get("TOKEN").map(String::as_str), Some("t"));
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

        toggle_toml_server(&path, "foo", false, &mut warnings).unwrap();
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        let document = read_toml(&path);
        let foo = document["mcp_servers"]["foo"]
            .as_table_like()
            .expect("inline table should be converted to a standard table");
        assert_eq!(
            foo.get("enabled").and_then(|item| item.as_bool()),
            Some(false)
        );
        assert_eq!(
            foo.get("command").and_then(|item| item.as_str()),
            Some("npx")
        );
        assert_eq!(
            foo.get("args")
                .and_then(|item| item.as_array())
                .map(|array| array.len()),
            Some(2)
        );
        assert_eq!(
            foo.get("env")
                .and_then(|item| item.as_table_like())
                .and_then(|env| env.get("TOKEN"))
                .and_then(|item| item.as_str()),
            Some("t")
        );

        let spec = McpServerSpec {
            transport: "http".to_string(),
            command: Some("npx".to_string()),
            cwd: None,
            bearer_token_env_var: None,
            args: vec!["-y".to_string(), "bar".to_string()],
            url: Some("https://example.com/mcp".to_string()),
            env: BTreeMap::from([("TOKEN".to_string(), "t".to_string())]),
            headers: BTreeMap::new(),
            disabled: false,
        };
        upsert_toml_server(&path, false, "foo", &spec, &mut warnings).unwrap();
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        let document = read_toml(&path);
        let foo = document["mcp_servers"]["foo"].as_table_like().unwrap();
        assert_eq!(
            foo.get("url").and_then(|item| item.as_str()),
            Some("https://example.com/mcp")
        );
        assert_eq!(
            foo.get("command").and_then(|item| item.as_str()),
            Some("npx")
        );
        assert_eq!(
            foo.get("env")
                .and_then(|item| item.as_table_like())
                .and_then(|env| env.get("TOKEN"))
                .and_then(|item| item.as_str()),
            Some("t")
        );
        // 重新启用后不再保留禁用标记。
        assert!(foo.get("enabled").is_none());
    }

    #[test]
    fn concurrent_json_writes_do_not_lose_updates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mcp.json");
        fs::write(&path, "{}").unwrap();

        let thread_count = 8;
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(thread_count));
        let handles: Vec<_> = (0..thread_count)
            .map(|index| {
                let barrier = barrier.clone();
                let path = path.clone();
                std::thread::spawn(move || {
                    let targets = vec![json_target("json", &path)];
                    let request = SyncMcpRequest {
                        server_id: format!("server-{index}"),
                        spec: stdio_spec(),
                        target_ids: vec!["json".to_string()],
                        from_library: false,
                        enable_only: false,
                    };
                    let mut warnings = Vec::new();
                    barrier.wait();
                    sync_mcp_to_targets(&request, &targets, &mut warnings, &mut BTreeSet::new())
                        .unwrap();
                    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }

        let value = read_json(&path);
        let servers = value["mcpServers"].as_object().unwrap();
        for index in 0..thread_count {
            let server_id = format!("server-{index}");
            assert!(
                servers.contains_key(&server_id),
                "concurrent write lost `{server_id}`: {servers:?}"
            );
        }
    }

    #[test]
    fn concurrent_toml_writes_do_not_lose_updates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "").unwrap();

        let thread_count = 8;
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(thread_count));
        let handles: Vec<_> = (0..thread_count)
            .map(|index| {
                let barrier = barrier.clone();
                let path = path.clone();
                std::thread::spawn(move || {
                    let targets = vec![toml_target("toml", &path)];
                    let request = SyncMcpRequest {
                        server_id: format!("server-{index}"),
                        spec: stdio_spec(),
                        target_ids: vec!["toml".to_string()],
                        from_library: false,
                        enable_only: false,
                    };
                    let mut warnings = Vec::new();
                    barrier.wait();
                    sync_mcp_to_targets(&request, &targets, &mut warnings, &mut BTreeSet::new())
                        .unwrap();
                    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }

        let document = read_toml(&path);
        let servers = document["mcp_servers"].as_table().unwrap();
        for index in 0..thread_count {
            let server_id = format!("server-{index}");
            assert!(
                servers.get(&server_id).is_some(),
                "concurrent write lost `{server_id}`"
            );
        }
    }

    #[test]
    fn concurrent_json_toggles_do_not_lose_updates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mcp.json");
        let thread_count = 8;
        let mut initial = Map::new();
        for index in 0..thread_count {
            let server_id = format!("server-{index}");
            initial.insert(
                server_id.clone(),
                serde_json::json!({ "command": "cockpit-cli", "args": ["mcp"] }),
            );
        }
        let root = serde_json::json!({ "mcpServers": initial });
        fs::write(&path, serde_json::to_string(&root).unwrap()).unwrap();

        let barrier = std::sync::Arc::new(std::sync::Barrier::new(thread_count));
        let handles: Vec<_> = (0..thread_count)
            .map(|index| {
                let barrier = barrier.clone();
                let path = path.clone();
                std::thread::spawn(move || {
                    let targets = vec![json_target("json", &path)];
                    let request = ToggleMcpTargetRequest {
                        server_id: format!("server-{index}"),
                        target_id: "json".to_string(),
                        enabled: false,
                    };
                    let mut warnings = Vec::new();
                    barrier.wait();
                    toggle_mcp_for_targets(&request, &targets, &mut warnings).unwrap();
                    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }

        let value = read_json(&path);
        let servers = value["mcpServers"].as_object().unwrap();
        for index in 0..thread_count {
            let server_id = format!("server-{index}");
            assert_eq!(
                servers[&server_id]["disabled"], true,
                "concurrent toggle lost `{server_id}`: {servers:?}"
            );
        }
    }

    #[test]
    fn batch_enable_retains_instance_credentials_and_preserves_other_servers() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.toml");
        let b = d.path().join("b.toml");
        fs::write(&a,"# untouched\n[mcp_servers.demo]\ncommand='team'\nenabled=false\n[mcp_servers.demo.env]\nTEAM='alpha'\n[mcp_servers.sibling]\ncommand='stay'\n").unwrap();
        let targets = [toml_target("a", &a), toml_target("b", &b)];
        let request = SyncMcpRequest {
            server_id: "demo".into(),
            target_ids: vec!["a".into(), "b".into(), "b".into()],
            from_library: false,
            enable_only: true,
            spec: stdio_spec(),
        };
        let errors =
            sync_mcp_to_targets(&request, &targets, &mut vec![], &mut BTreeSet::new()).unwrap();
        assert!(errors.is_empty(), "{errors:?}");
        let a_config = read_toml(&a);
        assert_eq!(
            a_config["mcp_servers"]["demo"]["command"].as_str(),
            Some("team")
        );
        assert_eq!(
            a_config["mcp_servers"]["demo"]["env"]["TEAM"].as_str(),
            Some("alpha")
        );
        assert_eq!(
            a_config["mcp_servers"]["sibling"]["command"].as_str(),
            Some("stay")
        );
        assert_eq!(
            read_toml(&b)["mcp_servers"]["demo"]["command"].as_str(),
            Some("cockpit-cli")
        );
        assert!(fs::read_to_string(a).unwrap().starts_with("# untouched"));
        assert!(read_target(&targets[0])
            .unwrap()
            .iter()
            .all(|(_, s)| !s.disabled));
    }

    #[test]
    fn native_json_variants_write_then_read_and_toggle_without_losing_client_fields() {
        let tmp = tempfile::tempdir().unwrap();
        for (key, path, disabled) in [
            ("workbuddy", "/mcpServers/demo", "disabled"),
            ("workbuddy_ai", "/mcpServers/demo", "disabled"),
            ("qoder_cn", "/mcpServers/demo", "disabled"),
            ("minimaxcode", "/mcpServers/demo", "enabled"),
            ("zcode", "/mcp/servers/demo", "enabled"),
            ("t3code", "/mcpServers/demo", "enabled"),
            ("antigravity", "/mcpServers/demo", "disabled"),
            ("kiro", "/mcpServers/demo", "disabled"),
            ("codebuddy", "/mcpServers/demo", "disabledMcpServers"),
            ("gemini_cli", "/mcpServers/demo", "excluded"),
            ("copilot_cli", "/mcpServers/demo", "settings"),
        ] {
            let file = tmp.path().join(key).join("mcp.json");
            let mut target = json_target(key, &file);
            target.platform_key = key.into();
            let remote = McpServerSpec {
                transport: "http".into(),
                url: Some("https://example.invalid/mcp".into()),
                ..Default::default()
            };
            edit_target(&target, "demo", Edit::Write(&remote)).unwrap();
            let mut data = read_json(&file);
            let server = data.pointer_mut(path).unwrap();
            let url_key = match key {
                "antigravity" => "serverUrl",
                "gemini_cli" => "httpUrl",
                _ => "url",
            };
            assert_eq!(server[url_key], "https://example.invalid/mcp", "{key}");
            server["timeout"] = serde_json::json!(19);
            data["theme"] = serde_json::json!("light");
            fs::write(&file, data.to_string()).unwrap();
            edit_target(&target, "demo", Edit::Set(false)).unwrap();
            let data = read_json(&file);
            match disabled {
                "disabled" => assert_eq!(data.pointer(path).unwrap()["disabled"], true),
                "enabled" => assert_eq!(data.pointer(path).unwrap()["enabled"], false),
                "disabledMcpServers" => assert_eq!(data["disabledMcpServers"][0], "demo"),
                "excluded" => assert_eq!(data["mcp"]["excluded"][0], "demo"),
                "settings" => assert_eq!(
                    read_json(&file.with_file_name("settings.json"))["disabledMcpServers"][0],
                    "demo"
                ),
                _ => unreachable!(),
            }
            edit_target(&target, "demo", Edit::Set(true)).unwrap();
            assert_eq!(read_json(&file).pointer(path).unwrap()["timeout"], 19);
            edit_target(&target, "demo", Edit::Remove).unwrap();
            assert!(read_json(&file).pointer(path).is_none());
            assert_eq!(read_json(&file)["theme"], "light");
        }
    }
    #[test]
    fn connectors_are_not_claimed_and_read_failure_is_distinct_from_unconfigured() {
        let tmp = tempfile::tempdir().unwrap();
        let bad = tmp.path().join("broken");
        let buddy = tmp.path().join("mcp.json");
        let good = r#"{"mcpServers":{"private":{"managedBy":"connector","command":"x"}}}"#;
        fs::write(&buddy, good).unwrap();
        fs::write(&bad, r#"{"mcpServers":[]}"#).unwrap();
        let mut targets = [
            json_target("invalid", &bad),
            json_target("workbuddy", &buddy),
            json_target("missing", &tmp.path().join("absent")),
        ];
        let mut warnings = vec![];
        assert_eq!(collect_entries(&mut targets, None, &mut warnings).len(), 1);
        assert!(targets[0].read_error.is_some());
        assert!(targets[2].read_error.is_none());
        assert!(edit_target(&targets[1], "private", Edit::Write(&stdio_spec())).is_err());
        assert_eq!(fs::read_to_string(&buddy).unwrap(), good);
    }
}
