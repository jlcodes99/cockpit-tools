//! Qoder 1.38 usage envelope. Keep account/enterprise scopes separate.
use serde_json::Value;

pub fn is_envelope(raw: &Value) -> bool {
    ["displayMode", "qoderUsage", "enterpriseUsage"]
        .iter()
        .any(|key| raw.get(*key).is_some())
}

pub fn personal(raw: &Value) -> Option<&Value> {
    if raw.get("displayMode").and_then(Value::as_str) == Some("enterprise") {
        return None;
    }
    if let Some(value) = raw.get("qoderUsage").filter(|v| v.is_object()) {
        return Some(value);
    }
    if !is_envelope(raw) && raw.is_object() {
        return Some(raw);
    }
    None
}

pub fn enterprise(raw: &Value) -> Option<&Value> {
    match raw.get("displayMode").and_then(Value::as_str) {
        Some("enterprise" | "hybrid") => raw.get("enterpriseUsage").filter(|v| v.is_object()),
        _ => None,
    }
}

/// Qoder's quota payload reports `percentage` as a 0–1 ratio; older data used 0–100.
pub fn percent_points(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    (if value <= 1.0 { value * 100.0 } else { value }).clamp(0.0, 100.0)
}

pub fn derived_percent(used: Option<f64>, total: Option<f64>) -> Option<f64> {
    match (used, total) {
        (Some(used), Some(total)) if total > 0.0 => {
            Some(((used / total) * 100.0).clamp(0.0, 100.0))
        }
        _ => None,
    }
}

pub fn scoped_credits(raw: &Value) -> Option<(Option<f64>, Option<f64>, Option<f64>, Option<f64>)> {
    if !is_envelope(raw) && !raw.is_null() && raw.get("userQuota").is_none() {
        return None;
    }
    let Some(usage) = personal(raw) else {
        return Some((None, None, None, None));
    };
    let number = |value: Option<&Value>| {
        value
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
    };
    let bucket = usage.get("userQuota");
    let used = number(bucket.and_then(|v| v.get("used")));
    let total = number(bucket.and_then(|v| v.get("total")));
    let remaining = number(bucket.and_then(|v| v.get("remaining")));
    let percent = derived_percent(used, total).or_else(|| {
        number(bucket.and_then(|v| v.get("percentage")))
            .or_else(|| number(usage.get("totalUsagePercentage")))
            .map(percent_points)
    });
    Some((used, total, remaining, percent))
}
