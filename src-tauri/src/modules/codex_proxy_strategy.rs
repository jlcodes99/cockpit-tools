//! 自建多节点策略的纯逻辑：把用户勾选的节点副本与一个分组组装成新的来源 catalog。
//! 本模块不读写磁盘、不发起网络请求、也不接触账号：来源查询、落盘与解绑由调用方负责。
//! 保存的是原来源 outbound 的副本，账号与统一代理仍按来源 ID / 资源 ID 引用，不依赖易变的显示名。
use crate::modules::codex_proxy_subscription_parser::{
    self as parser, ParsedCatalog, ParsedGroup, ParsedNode,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

/// 策略来源的 kind：与 `subscription` / `manual` 并列的第三类 catalog 来源。
pub const KIND: &str = "strategy";
/// 单个策略的成员上限：与分组可执行规模、绑定后每条连接的开销保持一致。
pub const MAX_MEMBERS: usize = 64;
/// 自动分组的兜底健康检查地址，与编码缺失参数时使用的值一致。
const DEFAULT_TEST_URL: &str = "https://www.gstatic.com/generate_204";
const DEFAULT_INTERVAL: u64 = 30;
const DEFAULT_TOLERANCE: u16 = 50;
const INTERVAL_RANGE: (u64, u64) = (30, 3600);
/// 超时按秒保存，写入内核配置时再换算成毫秒；上限 30 秒足够覆盖慢节点健康检查。
const TIMEOUT_RANGE: (u64, u64) = (1, 30);
const TOLERANCE_RANGE: (u64, u64) = (0, 1000);
/// 固定错误码：校验失败不向 IPC 暴露内部细节。
const INVALID: &str = "CATALOG_INVALID";
const KINDS: [&str; 4] = ["select", "fallback", "url-test", "load-balance"];

/// 策略成员：指向某个来源里的一个受支持节点，保存时复制它的 outbound。
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrategyMember {
    pub source_id: String,
    pub item_id: String,
}

/// 策略参数：全部可选，缺省时使用内核与编码共用的预设值。
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrategyOptions {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub interval: Option<i64>,
    #[serde(default)]
    pub timeout: Option<i64>,
    #[serde(default)]
    pub tolerance: Option<i64>,
    #[serde(default)]
    pub lazy: Option<bool>,
}

/// 待复制的节点定义：由调用方从原来源解析出来，本模块只负责组装。
pub struct StrategyNode {
    pub name: String,
    pub protocol: String,
    pub outbound: Value,
    pub dependencies: Option<ParsedCatalog>,
}

pub fn copy_node(node: &ParsedNode, catalog: &ParsedCatalog, rescope: bool) -> Result<StrategyNode, String> {
    if let Some(profile) = &catalog.native {
        let (target, selections) = parser::native::binding_target(catalog, &node.id, &Default::default())?;
        return Ok(StrategyNode { name:node.name.clone(),protocol:node.protocol.clone(),
            outbound:parser::native::envelope(profile,target,selections),dependencies:None });
    }
    let mut copy = StrategyNode {
        name: node.name.clone(), protocol: node.protocol.clone(),
        outbound: node.outbound.clone().ok_or(INVALID)?, dependencies: None,
    };
    if parser::dialer(node).is_some_and(|d| d != "DIRECT") {
        let (outbound, nodes, groups) = copy_dependencies(&copy, catalog, rescope)?;
        copy.outbound = outbound;
        copy.dependencies = Some(ParsedCatalog { native: None, nodes, groups });
    }
    Ok(copy)
}

/// 校验后的参数：数值已收敛到编码与内核都接受的区间。
struct Resolved {
    url: Option<String>,
    interval: Option<u64>,
    timeout_ms: Option<u64>,
    tolerance: Option<u16>,
}

/// All sources execute the same native Mihomo group strategies.
pub fn group_supported(_source_kind: &str, group_kind: &str) -> bool {
    KINDS.contains(&group_kind)
}

/// 与订阅解析器一致的稳定 ID 方案：同一个名称始终得到同一个 ID。
fn stable_id(kind: &str, value: &str) -> String {
    format!("{:x}", Sha256::digest(format!("{kind}:{value}")))[..24].into()
}

/// 分组 ID 由来源 ID 派生：改名或调整成员都不会让已有账号绑定、来源默认项失效。
pub fn group_id(source_id: &str) -> String {
    stable_id("strategy", source_id)
}

/// 来源改名时同步分组名：分组 ID 不变，已有账号绑定与来源默认项继续可用。
pub fn rename_group(catalog: &mut ParsedCatalog, name: &str) -> Result<(), String> {
    if catalog.nodes.iter().any(|node| node.name == name) {
        // 分组名与成员同名时编码会解析到节点，策略会被静默跳过。
        return Err(INVALID.into());
    }
    let group = catalog.groups.first_mut().ok_or_else(|| INVALID.to_string())?;
    group.name = name.to_owned();
    Ok(())
}

fn node_id(name: &str) -> String {
    stable_id("node", name)
}

fn bounded(value: i64, (min, max): (u64, u64)) -> Result<u64, String> {
    let value = u64::try_from(value).map_err(|_| INVALID.to_string())?;
    (min..=max)
        .contains(&value)
        .then_some(value)
        .ok_or_else(|| INVALID.to_string())
}

/// 健康检查地址不接受凭据、片段或非 http(s) 协议，避免把用户输入当成任意目标。
fn test_url(raw: &str) -> Result<String, String> {
    let url = url::Url::parse(raw).map_err(|_| INVALID.to_string())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || raw.len() > 2048
    {
        return Err(INVALID.into());
    }
    Ok(raw.to_owned())
}

fn resolved(options: &StrategyOptions) -> Result<Resolved, String> {
    Ok(Resolved {
        url: options
            .url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(test_url)
            .transpose()?,
        interval: options
            .interval
            .map(|value| bounded(value, INTERVAL_RANGE))
            .transpose()?,
        timeout_ms: options
            .timeout
            .map(|value| bounded(value, TIMEOUT_RANGE))
            .transpose()?
            .map(|seconds| seconds * 1000),
        tolerance: options
            .tolerance
            .map(|value| {
                let value = bounded(value, TOLERANCE_RANGE)?;
                u16::try_from(value).map_err(|_| INVALID.to_string())
            })
            .transpose()?,
    })
}

/// 保存前校验：类型、成员与参数都必须先合法，校验失败只返回固定错误码。
pub fn validate(
    kind: &str,
    members: &[StrategyMember],
    options: &StrategyOptions,
) -> Result<(), String> {
    if !KINDS.contains(&kind) || members.is_empty() || members.len() > MAX_MEMBERS {
        return Err(INVALID.into());
    }
    let mut seen = HashSet::with_capacity(members.len());
    let invalid = members.iter().any(|member| {
        member.source_id.is_empty()
            || member.source_id.len() > 64
            || member.item_id.is_empty()
            || member.item_id.len() > 64
            || !seen.insert((member.source_id.as_str(), member.item_id.as_str()))
    });
    if invalid {
        return Err(INVALID.into());
    }
    resolved(options).map(|_| ())
}

/// 回读策略参数：编辑弹框据此恢复上次设置，避免「编辑一次就重置成默认值」。
/// 只返回脱敏后的策略参数，不含任何节点地址或凭据。
pub fn options_view(catalog: &ParsedCatalog) -> Option<Value> {
    let group = catalog.groups.first()?;
    let native = group.native.as_ref();
    let mut value = json!({ "kind": group.kind });
    let object = value.as_object_mut()?;
    if let Some(url) = group
        .url
        .as_deref()
        .or_else(|| native.and_then(|value| value.get("url")).and_then(Value::as_str))
    {
        object.insert("url".into(), json!(url));
    }
    if let Some(interval) = group
        .interval
        .or_else(|| native.and_then(|value| value.get("interval")).and_then(Value::as_u64))
    {
        object.insert("interval".into(), json!(interval));
    }
    let tolerance = group
        .tolerance
        .map(u64::from)
        .or_else(|| native.and_then(|value| value.get("tolerance")).and_then(Value::as_u64));
    if let Some(tolerance) = tolerance {
        object.insert("tolerance".into(), json!(tolerance));
    }
    // 落盘的是毫秒，表单与校验都用秒。
    if let Some(timeout_ms) = native
        .and_then(|value| value.get("timeout"))
        .and_then(Value::as_u64)
    {
        object.insert("timeout".into(), json!(timeout_ms / 1000));
    }
    if group.kind != "select" {
        object.insert("lazy".into(), json!(true));
    }
    Some(value)
}

/// 分组写进内核时的原生配置：select 不做健康检查，load-balance 不支持 timeout。
fn native(kind: &str, resolved: &Resolved) -> Value {
    if kind == "select" {
        return json!({"type": "select"});
    }
    let mut native = json!({
        "type": kind,
        "url": resolved.url.clone().unwrap_or_else(|| DEFAULT_TEST_URL.into()),
        "interval": resolved.interval.unwrap_or(DEFAULT_INTERVAL),
    });
    if kind == "url-test" {
        native["tolerance"] = json!(resolved.tolerance.unwrap_or(DEFAULT_TOLERANCE));
    }
    if kind != "load-balance" {
        if let Some(timeout) = resolved.timeout_ms {
            native["timeout"] = json!(timeout);
        }
    }
    native["lazy"] = json!(true);
    native
}

/// 组装策略来源的 catalog：节点按名称去重并保留勾选顺序，分组 members 的顺序即主备顺序。
pub fn build(
    name: &str,
    kind: &str,
    options: &StrategyOptions,
    group_id: String,
    copies: Vec<StrategyNode>,
) -> Result<ParsedCatalog, String> {
    if !KINDS.contains(&kind) {
        return Err(INVALID.into());
    }
    let resolved = resolved(options)?;
    let mut seen = HashSet::with_capacity(copies.len());
    let mut nodes = Vec::with_capacity(copies.len());
    let mut members = Vec::with_capacity(copies.len());
    let mut dependencies = Vec::new();
    let mut dependency_groups = Vec::new();
    for mut copy in copies {
        // 同名节点只保留首次勾选的定义，避免内核配置里出现重复的代理名。
        if !seen.insert(copy.name.clone()) {
            continue;
        }
        members.push(copy.name.clone());
        if let Some(mut catalog) = copy.dependencies.take() {
            dependencies.append(&mut catalog.nodes);
            dependency_groups.append(&mut catalog.groups);
        }
        nodes.push(ParsedNode {
            id: node_id(&copy.name),
            name: copy.name,
            protocol: copy.protocol,
            outbound: Some(copy.outbound),
            error: None,
        });
    }
    // 分组名与成员同名时，编码会按名称优先解析到节点，策略组会被静默跳过。
    if members.is_empty()
        || members.len() > MAX_MEMBERS
        || members.iter().any(|member| member == name)
    {
        return Err(INVALID.into());
    }
    let auto = kind != "select";
    let group = ParsedGroup {
        id: group_id,
        name: name.to_owned(),
        kind: kind.to_owned(),
        members,
        url: auto.then(|| {
            resolved
                .url
                .clone()
                .unwrap_or_else(|| DEFAULT_TEST_URL.into())
        }),
        interval: auto.then(|| resolved.interval.unwrap_or(DEFAULT_INTERVAL)),
        tolerance: (kind == "url-test")
            .then(|| resolved.tolerance.unwrap_or(DEFAULT_TOLERANCE)),
        error: None,
        native: Some(native(kind, &resolved)),
    };
    nodes.extend(dependencies);
    let mut groups = vec![group];
    groups.extend(dependency_groups);
    if nodes.len() + groups.len() > 512 { return Err(INVALID.into()); }
    let mut catalog = ParsedCatalog { native: None, nodes, groups };
    // 用解析器同一套规则确认成员可解析，避免落盘一个当前就无法执行的分组。
    parser::validate(&mut catalog).map_err(|_| INVALID.to_string())?;
    if catalog
        .groups
        .first()
        .is_some_and(|group| group.error.is_some())
    {
        return Err(INVALID.into());
    }
    Ok(catalog)
}

/// A strategy copies the complete chain, keeping dependencies scoped to that
/// member so identically named relays in two subscriptions cannot be mixed.
fn copy_dependencies(copy: &StrategyNode, catalog: &ParsedCatalog, rescope: bool) -> Result<(Value, Vec<ParsedNode>, Vec<ParsedGroup>), String> {
    use crate::modules::codex_proxy_catalog_binding as binding;
    let node_index: std::collections::HashMap<_, _> = catalog.nodes.iter().map(|n| (n.name.as_str(), n)).collect();
    let group_index: std::collections::HashMap<_, _> = catalog.groups.iter().map(|g| (g.name.as_str(), g)).collect();
    let scoped = |name: &str| if !rescope || name == copy.name || binding::is_builtin_name(name) {
        name.to_owned()
    } else { format!("{} · {}", name.chars().take(40).collect::<String>(), &stable_id(&copy.name, name)[..12]) };
    let mut pending = vec![copy.name.clone()];
    let mut seen = HashSet::new();
    let mut nodes = Vec::new();
    let mut groups = Vec::new();
    let mut root = copy.outbound.clone();
    while let Some(name) = pending.pop() {
        if !seen.insert(name.clone()) || binding::is_builtin_name(&name) { continue; }
        if seen.len() > 512 { return Err(INVALID.into()); }
        if let Some(node) = node_index.get(name.as_str()) {
            let mut node = (*node).clone();
            if let Some(dialer) = parser::dialer(&node).map(str::to_owned) {
                pending.push(dialer.clone());
                node.outbound.as_mut().ok_or(INVALID)?["proxy"]["dialer-proxy"] = json!(scoped(&dialer));
            }
            if name == copy.name { root = node.outbound.ok_or(INVALID)?; } else {
                node.name = scoped(&name); node.id = node_id(&node.name); nodes.push(node);
            }
        } else if let Some(group) = group_index.get(name.as_str()) {
            let mut group = (*group).clone();
            pending.extend(group.members.clone());
            group.name = scoped(&name); group.id = stable_id("group", &group.name);
            group.members = group.members.iter().map(|m| scoped(m)).collect();
            if let Some(native) = &mut group.native {
                native["name"] = json!(group.name); native["proxies"] = json!(group.members);
                if let Some(selected) = native.get("default-selected").and_then(Value::as_str).map(str::to_owned) {
                    native["default-selected"] = json!(scoped(&selected));
                }
            }
            groups.push(group);
        } else { return Err(INVALID.into()); }
    }
    Ok((root, nodes, groups))
}
