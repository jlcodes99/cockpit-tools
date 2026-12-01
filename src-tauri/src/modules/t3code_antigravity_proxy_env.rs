//! Pure projection of a managed loopback proxy into one T3 provider environment.
//! The caller must encrypt the complete returned snapshot before persisting it.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::fmt;

const KEYS: [&str; 8] = [
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "http_proxy",
    "https_proxy",
    "all_proxy",
    "NO_PROXY",
    "no_proxy",
];
const INVALID_ENV: &str = "T3_ANTIGRAVITY_PROXY_ENV_INVALID";
const INVALID_OVERRIDES: &str = "T3_ANTIGRAVITY_PROXY_OVERRIDES_INVALID";
const INVALID_STATE: &str = "T3_ANTIGRAVITY_PROXY_STATE_INVALID";
const MAX_ROWS: usize = 2048;
const MAX_ORIGINAL_ROWS: usize = 256;
const MAX_SNAPSHOT_BYTES: usize = 64 * 1024;
const MAX_ENV_BYTES: usize = 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
#[serde(try_from = "Value")]
pub(super) struct ProxyEnvironmentState {
    version: u8,
    original_environment_present: bool,
    original_len: usize,
    original: Vec<OriginalRow>,
    applied: Vec<(String, String)>,
}

// Neither the original rows nor the applied URL may escape through Debug.
impl fmt::Debug for ProxyEnvironmentState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProxyEnvironmentState")
            .field("version", &self.version)
            .field("original_rows", &self.original.len())
            .field("applied_keys", &self.applied.len())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OriginalRow {
    index: usize,
    row: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StateWire {
    version: u8,
    original_environment_present: bool,
    original_len: usize,
    original: Vec<OriginalRow>,
    applied: Vec<(String, String)>,
}

// Deserialize through Value so serde's type/unknown-field errors cannot include
// a malicious URL or secret reference. Both deserialization and project validate.
impl TryFrom<Value> for ProxyEnvironmentState {
    type Error = String;

    fn try_from(value: Value) -> Result<Self, Self::Error> {
        bounded_value(&value, MAX_SNAPSHOT_BYTES).map_err(|_| INVALID_STATE.to_owned())?;
        let wire: StateWire =
            serde_json::from_value(value).map_err(|_| INVALID_STATE.to_owned())?;
        let state = Self {
            version: wire.version,
            original_environment_present: wire.original_environment_present,
            original_len: wire.original_len,
            original: wire.original,
            applied: wire.applied,
        };
        validate_state(&state)?;
        Ok(state)
    }
}

/// None without a previous snapshot is inheritance: it never creates an env.
/// Validation and all construction complete before the single final mutation.
pub(super) fn project(
    entry: &mut Map<String, Value>,
    overrides: Option<&[(String, String)]>,
    previous: Option<&ProxyEnvironmentState>,
) -> Result<Option<ProxyEnvironmentState>, String> {
    let rows = environment(entry)?;
    if let Some(state) = previous {
        validate_state(state)?;
    }
    let applied = overrides.map(validate_overrides).transpose()?;

    let Some(applied) = applied else {
        let Some(state) = previous else {
            return Ok(None);
        };
        let (restored, removed_managed) = clear(rows, state);
        validate_environment_rows(&restored)?;
        let environment_was_present = entry.contains_key("environment");
        if restored.is_empty()
            && (!environment_was_present
                || (!state.original_environment_present && removed_managed))
        {
            entry.remove("environment");
        } else {
            entry.insert("environment".into(), Value::Array(restored));
        }
        return Ok(None);
    };

    let state = match previous {
        Some(old) => ProxyEnvironmentState {
            version: old.version,
            original_environment_present: old.original_environment_present,
            original_len: old.original_len,
            original: old.original.clone(),
            applied,
        },
        None => ProxyEnvironmentState {
            version: 1,
            original_environment_present: entry.contains_key("environment"),
            original_len: rows.len(),
            original: rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row_group(row).is_some())
                .map(|(index, row)| OriginalRow {
                    index,
                    row: row.clone(),
                })
                .collect(),
            applied,
        },
    };
    validate_state(&state)?;
    let mut next: Vec<Value> = rows
        .iter()
        .filter(|row| row_group(row).is_none())
        .cloned()
        .collect();
    next.extend(state.applied.iter().map(|(name, value)| {
        json!({
            "name": name, "value": value,
        })
    }));
    // Removing proxy rows and appending exactly eight can exceed the input cap.
    validate_environment_rows(&next)?;
    entry.insert("environment".into(), Value::Array(next));
    Ok(Some(state))
}

fn environment(entry: &Map<String, Value>) -> Result<&[Value], String> {
    match entry.get("environment") {
        None => Ok(&[]),
        Some(Value::Array(rows)) => {
            validate_environment_rows(rows)?;
            Ok(rows)
        }
        _ => Err(INVALID_ENV.into()),
    }
}

fn validate_environment_rows(rows: &[Value]) -> Result<(), String> {
    if rows.len() > MAX_ROWS {
        return Err(INVALID_ENV.into());
    }
    let mut budget = Budget::new(MAX_ENV_BYTES);
    for row in rows {
        validate_row(row).map_err(|_| INVALID_ENV.to_owned())?;
        budget.value(row, 0).map_err(|_| INVALID_ENV.to_owned())?;
    }
    Ok(())
}

fn validate_row(row: &Value) -> Result<(), ()> {
    let object = row.as_object().ok_or(())?;
    let name = object.get("name").and_then(Value::as_str).ok_or(())?;
    if name.is_empty()
        || name.len() > 256
        || name.trim() != name
        || name.contains('=')
        || name.chars().any(char::is_control)
    {
        return Err(());
    }
    match object.get("value") {
        Some(Value::String(_) | Value::Object(_)) => Ok(()),
        _ => Err(()),
    }
}

fn group(name: &str) -> Option<usize> {
    ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"]
        .iter()
        .position(|key| name.eq_ignore_ascii_case(key))
}

fn row_group(row: &Value) -> Option<usize> {
    group(row.get("name")?.as_str()?)
}

/// Translate only our canonical, credential-free loopback ingress. The shared
/// router advertises SOCKS5H, while the same port supports HTTP CONNECT for ACP.
pub(super) fn http_connect_endpoint(ingress: &str) -> Result<String, String> {
    let port = ingress
        .strip_prefix("socks5h://127.0.0.1:")
        .or_else(|| ingress.strip_prefix("http://127.0.0.1:"))
        .filter(|port| valid_port(port))
        .ok_or_else(|| INVALID_OVERRIDES.to_owned())?;
    Ok(format!("http://127.0.0.1:{port}"))
}

fn valid_port(port: &str) -> bool {
    !port.is_empty()
        && port.len() <= 5
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && matches!(port.parse::<u16>(), Ok(1..=u16::MAX))
}

fn validate_overrides(overrides: &[(String, String)]) -> Result<Vec<(String, String)>, String> {
    let invalid = || INVALID_OVERRIDES.to_owned();
    if overrides.len() != KEYS.len() {
        return Err(invalid());
    }
    let mut values: [Option<&str>; 8] = [None; 8];
    for (name, value) in overrides {
        let index = KEYS
            .iter()
            .position(|key| *key == name)
            .ok_or_else(invalid)?;
        if values[index].replace(value).is_some() || value.len() > 256 {
            return Err(invalid());
        }
    }
    let url = values[0].ok_or_else(invalid)?;
    let port = url.strip_prefix("http://127.0.0.1:").ok_or_else(invalid)?;
    if !valid_port(port) || values[..6].iter().any(|value| *value != Some(url)) {
        return Err(invalid());
    }
    let bypass = values[6].ok_or_else(invalid)?;
    if bypass.is_empty()
        || values[7] != Some(bypass)
        || bypass.split(',').any(|host| {
            !matches!(
                host.trim(),
                "localhost" | "127.0.0.1" | "[::1]" | "::1" | "127.0.0.0/8" | "::1/128"
            )
        })
    {
        return Err(invalid());
    }
    Ok(KEYS
        .iter()
        .enumerate()
        .map(|(index, key)| ((*key).to_owned(), values[index].unwrap().to_owned()))
        .collect())
}

fn validate_state(state: &ProxyEnvironmentState) -> Result<(), String> {
    let invalid = || INVALID_STATE.to_owned();
    if state.version != 1
        || state.original_len > MAX_ROWS
        || state.original.len() > MAX_ORIGINAL_ROWS
        || (!state.original_environment_present
            && (state.original_len != 0 || !state.original.is_empty()))
    {
        return Err(invalid());
    }
    let canonical = validate_overrides(&state.applied).map_err(|_| invalid())?;
    if canonical != state.applied {
        return Err(invalid());
    }
    let mut budget = Budget::new(MAX_SNAPSHOT_BYTES - 4096);
    let mut previous_index = None;
    for original in &state.original {
        if original.index >= state.original_len
            || previous_index.is_some_and(|index| index >= original.index)
            || row_group(&original.row).is_none()
        {
            return Err(invalid());
        }
        validate_row(&original.row).map_err(|_| invalid())?;
        budget.take(32).map_err(|_| invalid())?;
        budget.value(&original.row, 0).map_err(|_| invalid())?;
        previous_index = Some(original.index);
    }
    Ok(())
}

fn clear(rows: &[Value], state: &ProxyEnvironmentState) -> (Vec<Value>, bool) {
    // A caller may retry after the environment write succeeded but state
    // persistence failed. Do not mistake restored values equal to our URL for
    // managed values and delete them on that retry.
    let mut baseline: Vec<Value> = rows
        .iter()
        .filter(|row| row_group(row).is_none())
        .cloned()
        .collect();
    for original in &state.original {
        baseline.insert(original.index.min(baseline.len()), original.row.clone());
    }
    if baseline == rows {
        return (baseline, false);
    }
    // After a partially restored clear, other groups can still contain manual
    // edits. Preserve each group's original rows independently on a stale-state
    // retry, even when an original value happens to equal our managed URL.
    let already_original: [bool; 4] = std::array::from_fn(|which| {
        rows.iter()
            .filter(|row| row_group(row) == Some(which))
            .eq(state
                .original
                .iter()
                .filter(|old| row_group(&old.row) == Some(which))
                .map(|old| &old.row))
    });
    let mut manually_changed = [false; 4];
    let mut present = [false; 8];
    for row in rows {
        let Some(which) = row_group(row) else {
            continue;
        };
        let name = row["name"].as_str().unwrap();
        let expected = &state.applied[if which == 3 { 6 } else { which }].1;
        if row.get("value").and_then(Value::as_str) != Some(expected.as_str()) {
            manually_changed[which] = true;
        } else if let Some(index) = KEYS.iter().position(|key| *key == name) {
            present[index] = true;
        }
    }
    // Missing managed members are manual deletions, not permission to revive a
    // prior value. Other unchanged keys can still be independently restored.
    for which in 0..4 {
        let (upper, lower) = if which == 3 {
            (6, 7)
        } else {
            (which, which + 3)
        };
        if !present[upper] || !present[lower] {
            manually_changed[which] = true;
        }
    }
    let mut removed_managed = false;
    let mut next: Vec<Value> = rows
        .iter()
        .filter(|row| {
            let Some(which) = row_group(row) else {
                return true;
            };
            if already_original[which] {
                return true;
            }
            let expected = &state.applied[if which == 3 { 6 } else { which }].1;
            let keep = row.get("value").and_then(Value::as_str) != Some(expected.as_str());
            removed_managed |= !keep;
            keep
        })
        .cloned()
        .collect();
    for original in &state.original {
        let which = row_group(&original.row).unwrap();
        if !manually_changed[which] && !already_original[which] {
            next.insert(original.index.min(next.len()), original.row.clone());
        }
    }
    (next, removed_managed)
}

// Bound nested secret-reference JSON without serializing it into an unbounded
// buffer. Counts escaped JSON string bytes and limits depth and node count.
struct Budget {
    bytes: usize,
    nodes: usize,
}
impl Budget {
    fn new(bytes: usize) -> Self {
        Self {
            bytes,
            nodes: 16_384,
        }
    }
    fn take(&mut self, bytes: usize) -> Result<(), ()> {
        self.bytes = self.bytes.checked_sub(bytes).ok_or(())?;
        Ok(())
    }
    fn string(&mut self, text: &str) -> Result<(), ()> {
        if text.len() > self.bytes {
            return Err(());
        }
        self.take(2)?;
        for ch in text.chars() {
            self.take(match ch {
                '"' | '\\' | '\n' | '\r' | '\t' | '\u{08}' | '\u{0c}' => 2,
                ch if ch <= '\u{1f}' => 6,
                ch => ch.len_utf8(),
            })?;
        }
        Ok(())
    }
    fn value(&mut self, value: &Value, depth: usize) -> Result<(), ()> {
        if depth > 32 || self.nodes == 0 {
            return Err(());
        }
        self.nodes -= 1;
        match value {
            Value::Null => self.take(4),
            Value::Bool(_) => self.take(5),
            Value::Number(number) => self.take(number.to_string().len()),
            Value::String(text) => self.string(text),
            Value::Array(values) => {
                self.take(2 + values.len())?;
                for item in values {
                    self.value(item, depth + 1)?;
                }
                Ok(())
            }
            Value::Object(values) => {
                self.take(2 + values.len())?;
                for (key, item) in values {
                    self.string(key)?;
                    self.take(1)?;
                    self.value(item, depth + 1)?;
                }
                Ok(())
            }
        }
    }
}
fn bounded_value(value: &Value, bytes: usize) -> Result<(), ()> {
    Budget::new(bytes).value(value, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_socks5h_ingress_uses_http_connect_on_the_same_port() {
        for port in [1, 41011, 65535] {
            let http = format!("http://127.0.0.1:{port}");
            assert_eq!(http_connect_endpoint(&format!("socks5h://127.0.0.1:{port}")).unwrap(), http);
            assert_eq!(http_connect_endpoint(&http).unwrap(), http);
        }
    }

    #[test]
    fn ingress_conversion_rejects_credentials_nonloopbacks_and_invalid_ports() {
        for invalid in [
            "socks5h://private:password@127.0.0.1:41011",
            "socks5h://example.com:41011",
            "socks5h://localhost:41011",
            "socks5h://127.0.0.1:0",
            "socks5h://127.0.0.1:65536",
            "socks5h://127.0.0.1:41011/path",
            "socks5h://127.0.0.1:41011?private=secret",
            "socks5://127.0.0.1:41011",
            "https://127.0.0.1:41011",
            "http://127.0.0.1:41011/",
            "http://127.0.0.1:41011\n",
            "",
        ] {
            assert_eq!(http_connect_endpoint(invalid).unwrap_err(), INVALID_OVERRIDES);
        }
    }

    fn overrides(port: u16) -> Vec<(String, String)> {
        KEYS.iter()
            .enumerate()
            .map(|(index, key)| {
                (
                    (*key).into(),
                    if index < 6 {
                        format!("http://127.0.0.1:{port}")
                    } else {
                        "localhost,127.0.0.1,[::1],::1".into()
                    },
                )
            })
            .collect()
    }
    fn entry(rows: Value) -> Map<String, Value> {
        json!({"driver":"antigravity", "config":{"keep":true}, "environment":rows,
            "other":{"secretRef":{"id":"do-not-display"}}})
        .as_object()
        .unwrap()
        .clone()
    }
    fn apply(
        entry: &mut Map<String, Value>,
        port: u16,
        old: Option<&ProxyEnvironmentState>,
    ) -> ProxyEnvironmentState {
        project(entry, Some(&overrides(port)), old)
            .unwrap()
            .unwrap()
    }
    fn unchanged_error(
        mut entry: Map<String, Value>,
        pairs: &[(String, String)],
        old: Option<&ProxyEnvironmentState>,
    ) -> String {
        let before = entry.clone();
        let error = project(&mut entry, Some(pairs), old).unwrap_err();
        assert_eq!(entry, before);
        error
    }

    #[test]
    fn inheritance_is_a_noop_and_does_not_create_environment() {
        let mut absent = json!({"config":{"keep":true}}).as_object().unwrap().clone();
        let before = absent.clone();
        assert!(project(&mut absent, None, None).unwrap().is_none());
        assert_eq!(absent, before);
        let mut empty = entry(json!([]));
        let before = empty.clone();
        project(&mut empty, None, None).unwrap();
        assert_eq!(empty, before);
    }

    #[test]
    fn apply_update_clear_preserves_first_baseline_and_exact_order() {
        let mut provider = entry(json!([
            {"name":"FIRST","value":"keep"},
            {"name":"hTtP_pRoXy","value":{"secretRef":{"id":"original-private"}}},
            {"name":"SECOND","value":{"ref":"unchanged"}},
            {"name":"HTTPS_PROXY","value":"old-proxy"},
            {"name":"http_proxy","value":"duplicate-original"},
            {"name":"NO_PROXY","value":"custom-before"}
        ]));
        let before = provider.clone();
        let first = apply(&mut provider, 12345, None);
        assert_eq!(provider["environment"].as_array().unwrap().len(), 10);
        assert_eq!(provider["config"], before["config"]);
        assert_eq!(provider["other"], before["other"]);
        let changed = apply(&mut provider, 23456, Some(&first));
        assert_eq!(changed.original.len(), first.original.len());
        assert!(provider["environment"]
            .as_array()
            .unwrap()
            .iter()
            .skip(2)
            .all(|row| {
                row["value"]
                    == if row_group(row) == Some(3) {
                        "localhost,127.0.0.1,[::1],::1"
                    } else {
                        "http://127.0.0.1:23456"
                    }
            }));
        project(&mut provider, None, Some(&changed)).unwrap();
        assert_eq!(provider, before);
    }

    #[test]
    fn absent_and_empty_environments_restore_their_distinct_shapes() {
        for had_environment in [false, true] {
            let mut provider = json!({"config":{"keep":true}}).as_object().unwrap().clone();
            if had_environment {
                provider.insert("environment".into(), json!([]));
            }
            let before = provider.clone();
            let snapshot = apply(&mut provider, 12345, None);
            project(&mut provider, None, Some(&snapshot)).unwrap();
            assert_eq!(provider, before);
        }
    }

    #[test]
    fn repeated_application_and_shuffled_overrides_are_idempotent() {
        let mut provider = entry(json!([{"name":"HTTP_PROXY","value":"old"}]));
        let state = apply(&mut provider, 12345, None);
        let before = provider.clone();
        let mut pairs = overrides(12345);
        pairs.reverse();
        let next = project(&mut provider, Some(&pairs), Some(&state))
            .unwrap()
            .unwrap();
        assert_eq!(provider, before);
        assert_eq!(
            serde_json::to_value(&state).unwrap(),
            serde_json::to_value(&next).unwrap()
        );
        project(&mut provider, None, Some(&next)).unwrap();
        let before = provider.clone();
        project(&mut provider, None, None).unwrap();
        assert_eq!(provider, before);
    }

    #[test]
    fn clear_keeps_user_proxy_values_and_secret_references_without_old_overwrite() {
        let mut provider = entry(json!([
            {"name":"HTTP_PROXY","value":"old-http"},
            {"name":"HTTPS_PROXY","value":"old-https"},
            {"name":"ALL_PROXY","value":"old-all"}
        ]));
        let snapshot = apply(&mut provider, 12345, None);
        let rows = provider["environment"].as_array_mut().unwrap();
        rows.iter_mut()
            .find(|row| row["name"] == "HTTP_PROXY")
            .unwrap()["value"] = json!("manually-changed");
        rows.push(json!({"name":"hTtPs_PrOxY","value":{"secretRef":"manual-secret"}}));
        project(&mut provider, None, Some(&snapshot)).unwrap();
        assert_eq!(
            provider["environment"],
            json!([
                {"name":"HTTP_PROXY","value":"manually-changed"},
                {"name":"hTtPs_PrOxY","value":{"secretRef":"manual-secret"}},
                {"name":"ALL_PROXY","value":"old-all"}
            ])
        );
    }

    #[test]
    fn clear_does_not_resurrect_proxy_keys_the_user_deleted() {
        let mut provider = entry(json!([{"name":"HTTP_PROXY","value":"old"}]));
        let snapshot = apply(&mut provider, 12345, None);
        provider["environment"]
            .as_array_mut()
            .unwrap()
            .retain(|row| row["name"] != "HTTP_PROXY");
        project(&mut provider, None, Some(&snapshot)).unwrap();
        assert!(provider["environment"].as_array().unwrap().is_empty());
    }

    #[test]
    fn clear_preserves_unrelated_rows_and_fields_added_after_apply() {
        let mut provider = json!({"config":{"keep":true}}).as_object().unwrap().clone();
        let snapshot = apply(&mut provider, 12345, None);
        provider["environment"]
            .as_array_mut()
            .unwrap()
            .insert(0, json!({"name":"NEW","value":{"secretRef":"keep"}}));
        provider.insert("extra".into(), json!([1, 2, 3]));
        project(&mut provider, None, Some(&snapshot)).unwrap();
        assert_eq!(
            provider["environment"],
            json!([{"name":"NEW","value":{"secretRef":"keep"}}])
        );
        assert_eq!(provider["extra"], json!([1, 2, 3]));
    }

    #[test]
    fn malformed_environment_is_rejected_atomically() {
        for rows in [
            json!(null),
            json!({}),
            json!([null]),
            json!([{"name":"HTTP_PROXY"}]),
            json!([{"name":3,"value":"x"}]),
            json!([{"name":"X","value":false}]),
            json!([{"name":"","value":"x"}]),
            json!([{"name":"bad\nname","value":"x"}]),
            json!([{"name":"HTTP_PROXY=hidden","value":"x"}]),
            json!([{"name":" HTTP_PROXY","value":"x"}]),
            json!([{"name":"HTTP_PROXY ","value":"x"}]),
        ] {
            let mut provider = entry(rows);
            let before = provider.clone();
            assert_eq!(project(&mut provider, None, None).unwrap_err(), INVALID_ENV);
            assert_eq!(provider, before);
            unchanged_error(provider, &overrides(12345), None);
        }
    }

    #[test]
    fn override_keys_must_be_complete_unique_and_canonical() {
        for index in 0..8 {
            let mut missing = overrides(12345);
            missing.remove(index);
            assert_eq!(
                unchanged_error(entry(json!([])), &missing, None),
                INVALID_OVERRIDES
            );
            let mut duplicate = overrides(12345);
            duplicate[index].0 = KEYS[(index + 1) % 8].into();
            assert_eq!(
                unchanged_error(entry(json!([])), &duplicate, None),
                INVALID_OVERRIDES
            );
        }
        for key in ["PATH", "Http_Proxy", "GOOGLE_API_KEY"] {
            let mut pairs = overrides(12345);
            pairs[0].0 = key.into();
            unchanged_error(entry(json!([])), &pairs, None);
        }
    }

    #[test]
    fn only_one_credential_free_loopback_http_endpoint_is_accepted() {
        for url in [
            "http://127.0.0.1:0",
            "http://127.0.0.1:65536",
            "http://127.0.0.1:1/",
            "http://127.0.0.1:1?q=x",
            "http://127.0.0.1:1#x",
            "http://user:secret@127.0.0.1:1",
            "https://127.0.0.1:1",
            "http://localhost:1",
            "http://[::1]:1",
            "http://127.0.0.2:1",
            "http://127.0.0.1:+1",
            "http://127.0.0.1: 1",
            "http://127.0.0.1:1\n",
        ] {
            let mut pairs = overrides(12345);
            for (_, value) in &mut pairs[..6] {
                *value = url.into();
            }
            assert_eq!(
                unchanged_error(entry(json!([])), &pairs, None),
                INVALID_OVERRIDES
            );
        }
        for port in [1, 65535] {
            apply(&mut entry(json!([])), port, None);
        }
        let mut mismatch = overrides(12345);
        mismatch[3].1 = "http://127.0.0.1:12346".into();
        unchanged_error(entry(json!([])), &mismatch, None);
    }

    #[test]
    fn bypass_list_must_match_and_contain_only_loopbacks() {
        for bypass in [
            "",
            "*",
            "example.test",
            ".localhost",
            "localhost,",
            "127.0.0.1:80",
            "localhost,example.test",
        ] {
            let mut pairs = overrides(12345);
            pairs[6].1 = bypass.into();
            pairs[7].1 = bypass.into();
            unchanged_error(entry(json!([])), &pairs, None);
        }
        let mut pairs = overrides(12345);
        pairs[7].1 = "localhost".into();
        unchanged_error(entry(json!([])), &pairs, None);
    }

    #[test]
    fn real_common_bypass_list_accepts_only_the_two_canonical_loopback_cidrs() {
        // Exact LOCAL_PROXY_BYPASS_HOSTS order from codex_protocol.rs, used by
        // process::antigravity_launch_proxy_pairs(Some(local_url)).
        let canonical = "127.0.0.1,127.0.0.0/8,localhost,::1,::1/128";
        let mut pairs = overrides(12345);
        pairs[6].1 = canonical.into();
        pairs[7].1 = canonical.into();
        let mut provider = entry(json!([]));
        let state = project(&mut provider, Some(&pairs), None).unwrap().unwrap();
        assert_eq!(state.applied[6].1, canonical);
        assert_eq!(state.applied[7].1, canonical);
        for cidr in [
            "127.0.0.0/0",
            "127.0.0.1/8",
            "127.0.0.0/7",
            "0.0.0.0/0",
            "10.0.0.0/8",
            "::/0",
            "::1/127",
            "::/128",
            "[::1]/128",
        ] {
            let mut pairs = overrides(12345);
            pairs[6].1 = cidr.into();
            pairs[7].1 = cidr.into();
            assert_eq!(
                unchanged_error(entry(json!([])), &pairs, None),
                INVALID_OVERRIDES
            );
        }
    }

    #[test]
    fn snapshots_round_trip_and_debug_never_discloses_originals_or_endpoint() {
        let mut provider =
            entry(json!([{"name":"HTTP_PROXY","value":{"secretRef":"never-print-me"}}]));
        let snapshot = apply(&mut provider, 12345, None);
        let encoded = serde_json::to_value(&snapshot).unwrap();
        let decoded: ProxyEnvironmentState = serde_json::from_value(encoded.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), encoded);
        let debug = format!("{snapshot:?}");
        for private in ["never-print-me", "127.0.0.1", "12345", "secretRef"] {
            assert!(!debug.contains(private));
        }
    }

    #[test]
    fn forged_snapshot_rows_and_metadata_are_rejected_before_mutation() {
        let mut provider = entry(json!([{"name":"HTTP_PROXY","value":"old"}]));
        let snapshot = apply(&mut provider, 12345, None);
        let before = provider.clone();
        let mut cases = Vec::new();
        let mut bad = snapshot.clone();
        bad.original[0].row["name"] = json!("PATH");
        cases.push(bad);
        let mut bad = snapshot.clone();
        bad.applied[0].0 = "PATH".into();
        cases.push(bad);
        let mut bad = snapshot.clone();
        bad.version = 2;
        cases.push(bad);
        let mut bad = snapshot.clone();
        bad.original[0].index = MAX_ROWS;
        cases.push(bad);
        let mut bad = snapshot.clone();
        bad.original_environment_present = false;
        cases.push(bad);
        let mut bad = snapshot.clone();
        bad.original.push(bad.original[0].clone());
        cases.push(bad);
        for forged in cases {
            assert_eq!(
                project(&mut provider, None, Some(&forged)).unwrap_err(),
                INVALID_STATE
            );
            assert_eq!(provider, before);
            assert_eq!(
                unchanged_error(provider.clone(), &overrides(23456), Some(&forged)),
                INVALID_STATE
            );
        }
    }

    #[test]
    fn deserialization_errors_are_static_even_for_forged_secret_values() {
        let provider = &mut entry(json!([]));
        let snapshot = apply(provider, 12345, None);
        let mut encoded = serde_json::to_value(&snapshot).unwrap();
        encoded["version"] = json!("http://secret@private-host.invalid");
        let error = serde_json::from_value::<ProxyEnvironmentState>(encoded)
            .unwrap_err()
            .to_string();
        assert_eq!(error, INVALID_STATE);
        let error =
            serde_json::from_value::<ProxyEnvironmentState>(json!({"secretRef":"do-not-print"}))
                .unwrap_err()
                .to_string();
        assert_eq!(error, INVALID_STATE);
    }

    #[test]
    fn clear_is_idempotent_even_if_the_caller_retries_with_the_old_snapshot() {
        let mut provider = entry(json!([
            {"name":"HTTP_PROXY","value":"http://127.0.0.1:12345"},
            {"name":"OTHER","value":"keep"}
        ]));
        let snapshot = apply(&mut provider, 12345, None);
        provider["environment"]
            .as_array_mut()
            .unwrap()
            .retain(|row| row["name"] != "OTHER");
        project(&mut provider, None, Some(&snapshot)).unwrap();
        let before = provider.clone();
        project(&mut provider, None, Some(&snapshot)).unwrap();
        assert_eq!(provider, before);
        assert_eq!(
            provider["environment"],
            json!([{"name":"HTTP_PROXY","value":"http://127.0.0.1:12345"}])
        );
    }

    #[test]
    fn stale_clear_preserves_restored_same_url_beside_other_manual_edits() {
        let mut provider = entry(json!([
            {"name":"HTTP_PROXY","value":"http://127.0.0.1:12345"},
            {"name":"HTTPS_PROXY","value":"old-https"}
        ]));
        let snapshot = apply(&mut provider, 12345, None);
        provider["environment"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|row| row["name"] == "HTTPS_PROXY")
            .unwrap()["value"] = json!("manual");
        project(&mut provider, None, Some(&snapshot)).unwrap();
        let before = provider.clone();
        project(&mut provider, None, Some(&snapshot)).unwrap();
        assert_eq!(provider, before);
        assert!(provider["environment"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "HTTP_PROXY"));
    }

    #[test]
    fn clearing_preserves_manual_deletion_of_the_entire_environment_field() {
        let mut provider = entry(json!([{"name":"HTTP_PROXY","value":"old"}]));
        let snapshot = apply(&mut provider, 12345, None);
        provider.remove("environment");
        project(&mut provider, None, Some(&snapshot)).unwrap();
        assert!(!provider.contains_key("environment"));
        let mut provider = json!({}).as_object().unwrap().clone();
        let snapshot = apply(&mut provider, 12345, None);
        provider.insert("environment".into(), json!([]));
        project(&mut provider, None, Some(&snapshot)).unwrap();
        assert_eq!(provider["environment"], json!([]));
    }

    #[test]
    fn clear_rejects_an_output_over_the_row_cap_without_partial_mutation() {
        let mut provider = entry(json!((0..MAX_ORIGINAL_ROWS)
            .map(|_| { json!({"name":"HTTP_PROXY","value":"original"}) })
            .collect::<Vec<_>>()));
        let snapshot = apply(&mut provider, 12345, None);
        let rows = provider["environment"].as_array_mut().unwrap();
        for _ in 0..(MAX_ROWS - KEYS.len()) {
            rows.push(json!({"name":"OTHER","value":"keep"}));
        }
        let before = provider.clone();
        assert_eq!(
            project(&mut provider, None, Some(&snapshot)).unwrap_err(),
            INVALID_ENV
        );
        assert_eq!(provider, before);
    }

    #[test]
    fn excess_original_rows_deep_secret_references_and_unknown_state_fields_fail() {
        let provider = entry(json!((0..=MAX_ORIGINAL_ROWS)
            .map(|_| { json!({"name":"HTTP_PROXY","value":"original"}) })
            .collect::<Vec<_>>()));
        assert_eq!(
            unchanged_error(provider, &overrides(12345), None),
            INVALID_STATE
        );
        let mut nested = json!("secret");
        for _ in 0..40 {
            nested = json!({"nested":nested});
        }
        let provider = entry(json!([{"name":"HTTP_PROXY","value":nested}]));
        assert_eq!(
            unchanged_error(provider, &overrides(12345), None),
            INVALID_ENV
        );
        let mut provider = entry(json!([]));
        let snapshot = apply(&mut provider, 12345, None);
        let mut encoded = serde_json::to_value(snapshot).unwrap();
        encoded["http://private-url.invalid"] = json!({"secretRef":"private"});
        assert_eq!(
            serde_json::from_value::<ProxyEnvironmentState>(encoded)
                .unwrap_err()
                .to_string(),
            INVALID_STATE
        );
    }

    #[test]
    fn oversize_inputs_and_snapshots_are_bounded_and_atomic() {
        let mut provider =
            entry(json!([{"name":"HTTP_PROXY","value":"x".repeat(MAX_SNAPSHOT_BYTES)}]));
        let before = provider.clone();
        assert_eq!(
            project(&mut provider, Some(&overrides(12345)), None).unwrap_err(),
            INVALID_STATE
        );
        assert_eq!(provider, before);
        let mut provider = entry(json!([]));
        let mut snapshot = apply(&mut provider, 12345, None);
        snapshot.original_environment_present = true;
        snapshot.original_len = 1;
        snapshot.original.push(OriginalRow {
            index: 0,
            row: json!({"name":"HTTP_PROXY","value":{"secretRef":"x".repeat(MAX_SNAPSHOT_BYTES)}}),
        });
        let before = provider.clone();
        assert_eq!(
            project(&mut provider, None, Some(&snapshot)).unwrap_err(),
            INVALID_STATE
        );
        assert_eq!(provider, before);
        let error = serde_json::from_value::<ProxyEnvironmentState>(
            serde_json::to_value(snapshot).unwrap(),
        )
        .unwrap_err()
        .to_string();
        assert_eq!(error, INVALID_STATE);
    }
}
