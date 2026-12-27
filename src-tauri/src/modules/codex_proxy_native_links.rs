//! Share links that need Mihomo's converter. Preview only recognizes the
//! scheme. Import validates the whole batch in one private file provider.
use super::{assets, envelope, inspect_profile, NativeProfile, ParsedCatalog, ParsedNode};
use crate::modules::codex_proxy_manual_import::fingerprint;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

const PROVIDER: &str = "links";
const FILE: &str = "links.txt";
const INVALID: &str = "SUBSCRIPTION_INVALID";

pub(crate) fn candidate(link: &str) -> Option<Value> {
    let (scheme, body) = link.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    // Schemes understood by Mihomo's common/convert.ConvertsV2Ray. Never send
    // an arbitrary URI to a network service or treat it as a subscription URL.
    if body.is_empty()
        || body.chars().any(char::is_control)
        || !matches!(
            scheme.as_str(),
            "anytls"
                | "hysteria"
                | "hysteria2"
                | "hy2"
                | "hysteria2+realm"
                | "hy2+realm"
                | "mierus"
                | "socks"
                | "ss"
                | "ssr"
                | "trojan"
                | "tuic"
                | "vless"
                | "vmess"
        )
    {
        return None;
    }
    Some(json!({"type":scheme,"shareLink":link}))
}

pub(crate) fn pending(node: &ParsedNode) -> bool {
    node.outbound
        .as_ref()
        .is_some_and(|v| v["shareLink"].is_string())
}

// A Mieru profile can declare one transport for each of several ports.
fn outputs(link: &str) -> usize {
    if link
        .get(..9)
        .is_some_and(|p| p.eq_ignore_ascii_case("mierus://"))
    {
        if let Ok(url) = url::Url::parse(link) {
            return url
                .query_pairs()
                .filter(|(key, _)| key == "port")
                .count()
                .max(1);
        }
    }
    1
}

pub(crate) async fn resolve(catalog: &mut ParsedCatalog) -> Result<(), String> {
    if catalog.native.is_some() || !catalog.nodes.iter().any(pending) {
        return Ok(());
    }
    let mut links = String::new();
    let mut counts = Vec::new();
    for node in catalog.nodes.iter().filter(|node| pending(node)) {
        let link = node.outbound.as_ref().ok_or(INVALID)?["shareLink"]
            .as_str()
            .ok_or(INVALID)?;
        counts.push(outputs(link));
        links.push_str(link);
        links.push('\n');
    }
    let asset = tokio::task::spawn_blocking(move || assets::put(links.as_bytes()))
        .await
        .map_err(|_| "CATALOG_STORAGE")??;
    let profile = NativeProfile {
        snapshot_id: String::new(),
        config: json!({"proxy-providers":{(PROVIDER):{
            "type":"file","path":FILE,
            // Nameless links are valid. Keep them distinct from engine builtins.
            "override":{"additional-prefix":"uri:"}
        }}}),
        files: BTreeMap::from([(FILE.to_owned(), asset)]),
        resource_directory: String::new(),
        rules_name: String::new(),
        names: BTreeMap::new(),
        members: BTreeMap::new(),
        unavailable_providers: Default::default(),
    };
    let parsed = inspect_profile(profile, false).await.map_err(|e| {
        if e == "PROXY_PROFILE_RESOURCE" {
            INVALID.to_owned()
        } else {
            e
        }
    })?;
    let profile = parsed.native.ok_or(INVALID)?;
    let decoded: Vec<_> = parsed
        .nodes
        .into_iter()
        .filter(|n| {
            n.outbound
                .as_ref()
                .is_some_and(|v| v["provider"] == PROVIDER)
        })
        .collect();
    // The converter skips malformed lines. Never attach the following link's
    // credentials to a different name or save a partial refresh as a success.
    if decoded.len() != counts.iter().sum::<usize>() {
        return Err(INVALID.into());
    }
    let mut counts = counts.into_iter();
    let mut decoded = decoded.into_iter();
    let mut names: HashSet<_> = catalog.nodes.iter().map(|n| n.name.clone()).collect();
    let mut additional = Vec::new();
    for node in catalog.nodes.iter_mut().filter(|node| pending(node)) {
        let id = fingerprint(node).ok_or(INVALID)?;
        for index in 0..counts.next().ok_or(INVALID)? {
            let native = decoded.next().ok_or(INVALID)?;
            let mut reference =
                envelope(&profile, native.outbound.ok_or(INVALID)?, BTreeMap::new());
            reference["shareId"] = json!(id);
            if index == 0 {
                reference["target"]["displayName"] = json!(node.name);
                node.protocol = native.protocol;
                node.outbound = Some(reference);
            } else {
                let mut extra = node.clone();
                extra.id = super::super::id("port", &format!("{}:{index}", node.id));
                let mut suffix = index + 1;
                loop {
                    extra.name = format!("{} ({suffix})", node.name);
                    if names.insert(extra.name.clone()) {
                        break;
                    }
                    suffix += 1;
                }
                reference["target"]["displayName"] = json!(extra.name);
                extra.outbound = Some(reference);
                additional.push(extra);
            }
        }
    }
    catalog.nodes.extend(additional);
    Ok(())
}
