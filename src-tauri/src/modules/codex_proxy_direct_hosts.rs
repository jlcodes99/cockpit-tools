use ipnet::IpNet;
use std::{collections::HashSet, net::IpAddr};

pub(crate) const INVALID: &str = "codex.proxy.directHosts.invalid";

fn normalize(raw: &str) -> Option<String> {
    if let Ok(network) = raw.parse::<IpNet>() {
        return Some(network.trunc().to_string());
    }
    let literal = raw
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(raw);
    if let Ok(address) = literal.parse::<IpAddr>() {
        return Some(address.to_string());
    }
    let name = raw
        .strip_prefix("*.")
        .or_else(|| raw.strip_prefix('.'))
        .unwrap_or(raw);
    let name = name.strip_suffix('.').unwrap_or(name);
    if name.len() > 253
        || !name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
    {
        return None;
    }
    Some(name.to_ascii_lowercase())
}

pub(crate) fn parse(raw: &str) -> Result<Vec<String>, String> {
    // Keep the serialized rules within the Windows process launch argument budget.
    if raw.len() > 4096 {
        return Err(INVALID.into());
    }
    let mut seen = HashSet::new();
    let mut rules = Vec::new();
    for entry in raw
        .split(|ch: char| ch == ',' || ch == ';' || ch.is_whitespace())
        .filter(|entry| !entry.is_empty())
    {
        let rule = normalize(entry).ok_or(INVALID)?;
        if seen.insert(rule.clone()) {
            rules.push(rule);
        }
    }
    Ok(rules)
}

pub(crate) fn matches(rules: &[String], host: &str) -> bool {
    let host = host.trim_matches(['[', ']']).trim_end_matches('.');
    let address = host.parse::<IpAddr>().ok();
    let host = host.to_ascii_lowercase();
    rules.iter().any(|rule| {
        if let Some(address) = address {
            if let Ok(network) = rule.parse::<IpNet>() {
                return network.contains(&address);
            }
            return rule.parse::<IpAddr>().ok() == Some(address);
        }
        host == *rule
            || host
                .strip_suffix(rule.as_str())
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}

pub(crate) fn chromium_rules(rules: &[String]) -> String {
    let mut result = String::from("localhost;127.0.0.1;[::1]");
    for rule in rules {
        match rule.parse::<IpAddr>() {
            Ok(IpAddr::V6(address)) => result.push_str(&format!(";[{address}]")),
            Ok(IpAddr::V4(_)) => {
                result.push(';');
                result.push_str(rule);
            }
            Err(_) if rule.contains('/') => {
                result.push(';');
                result.push_str(rule);
            }
            Err(_) => result.push_str(&format!(";{rule};*.{rule}")),
        }
    }
    result
}

fn is_builtin_loopback_rule(rule: &str) -> bool {
    matches!(rule, "localhost" | "127.0.0.1" | "::1")
}

pub(crate) fn extract_from_electron_args(args: &[String]) -> Vec<String> {
    let mut raw_values = Vec::new();
    let mut iter = args.iter().peekable();
    while let Some(arg) = iter.next() {
        let trimmed = arg.trim();
        if let Some(value) = trimmed.strip_prefix("--proxy-bypass-list=") {
            raw_values.push(value);
        } else if trimmed == "--proxy-bypass-list" {
            if let Some(next) = iter.peek().copied() {
                if !next.trim_start().starts_with('-') {
                    raw_values.push(next.as_str());
                    iter.next();
                }
            }
        }
    }

    let mut seen = HashSet::new();
    let mut rules = Vec::new();
    for raw in raw_values {
        let raw = raw.trim_matches(['"', '\'', '“', '”', '‘', '’']);
        for entry in raw
            .split(|ch: char| ch == ',' || ch == ';' || ch.is_whitespace())
            .map(|entry| entry.trim_matches(['"', '\'', '“', '”', '‘', '’']))
            .filter(|entry| !entry.is_empty())
        {
            let Some(rule) = normalize(entry) else {
                continue;
            };
            if is_builtin_loopback_rule(&rule) {
                continue;
            }
            if seen.insert(rule.clone()) {
                rules.push(rule);
            }
        }
    }
    rules
}

pub(crate) fn merge_rules(primary: &[String], extra: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut merged = Vec::with_capacity(primary.len() + extra.len());
    for rule in primary.iter().chain(extra.iter()) {
        let Some(normalized) = normalize(rule) else {
            continue;
        };
        if is_builtin_loopback_rule(&normalized) {
            continue;
        }
        if seen.insert(normalized.clone()) {
            merged.push(normalized);
        }
    }
    merged
}
