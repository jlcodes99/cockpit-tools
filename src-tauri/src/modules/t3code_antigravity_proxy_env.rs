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
