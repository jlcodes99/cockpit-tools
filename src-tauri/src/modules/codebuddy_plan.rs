//! Display-only subscription labels for CodeBuddy and domestic WorkBuddy.
//! The account overview reads the same package definitions and status values.
use crate::models::{codebuddy::CodebuddyAccount, workbuddy::WorkbuddyAccount};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::HashMap, sync::LazyLock};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rules {
    pro_packages: HashMap<String, String>,
    packages: HashMap<String, String>,
    enterprise_account_types: Vec<String>,
    resource_status: ResourceStatus,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResourceStatus {
    valid: f64,
    used_up: f64,
}

static RULES: LazyLock<Rules> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../src/types/codebuddyPackages.json"))
        .expect("invalid CodeBuddy package definitions")
});

pub(super) fn package_key(code: &str) -> Option<&'static str> {
    static KEYS: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
        RULES
            .pro_packages
            .iter()
            .chain(&RULES.packages)
            .map(|(key, value)| (value.as_str(), key.as_str()))
            .collect()
    });
    KEYS.get(code).copied()
}

pub(super) fn package_code(key: &str) -> &'static str {
    RULES
        .pro_packages
        .get(key)
        .unwrap_or_else(|| &RULES.packages[key])
}

pub(super) fn codebuddy_label(account: &CodebuddyAccount) -> Option<String> {
    display_label(
        account.profile_raw.as_ref(),
        account.quota_raw.as_ref(),
        account.usage_raw.as_ref(),
        account.payment_type.as_deref(),
        account.plan_type.as_deref(),
    )
}

pub(super) fn workbuddy_label(account: &WorkbuddyAccount) -> Option<String> {
    display_label(
        account.profile_raw.as_ref(),
        account.quota_raw.as_ref(),
        account.usage_raw.as_ref(),
        account.payment_type.as_deref(),
        account.plan_type.as_deref(),
    )
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().replace(',', "").parse().ok())
        .filter(|n| n.is_finite())
}

fn active_package(item: &Value, credits: bool) -> Option<&str> {
    // Compact credit records lack Status. The frontend normalizes those as active.
    if credits && item.get("PackageCode").and_then(Value::as_str).is_none() {
        return [
            "commodity_code",
            "commodityCode",
            "package_code",
            "packageCode",
        ]
        .iter()
        .find_map(|key| item.get(*key)?.as_str());
    }
    let status = item
        .get("Status")
        .or_else(|| item.get("status"))
        .and_then(number);
    let unlimited = item.get("Unlimited") == Some(&Value::Bool(true))
        || item.get("unlimited") == Some(&Value::Bool(true));
    if unlimited
        || status == Some(RULES.resource_status.valid)
        || status == Some(RULES.resource_status.used_up)
    {
        item.get("PackageCode")?.as_str()
    } else {
        None
    }
}

fn resource_label(items: &[Value], credits: bool) -> Option<&'static str> {
    let mut label = None;
    for item in items.iter().filter(|item| item.is_object()) {
        label.get_or_insert("FREE");
        let Some(code) = active_package(item, credits) else {
            continue;
        };
        if RULES.pro_packages.values().any(|value| value == code) {
            return Some("PRO");
        }
        if code == RULES.packages["gift"] {
            label = Some("TRIAL");
        }
    }
    label
}

pub(super) fn display_label(
    profile: Option<&Value>,
    quota: Option<&Value>,
    usage: Option<&Value>,
    payment: Option<&str>,
    plan: Option<&str>,
) -> Option<String> {
    let kind = profile.and_then(|v| v.get("type")).and_then(Value::as_str);
    if kind.is_some_and(|kind| {
        RULES
            .enterprise_account_types
            .iter()
            .any(|key| kind.eq_ignore_ascii_case(key))
    }) {
        return Some("ENTERPRISE".into());
    }
    // Match extractResourceAccounts: legacy Accounts take priority over compact resources.
    let root = quota
        .and_then(|q| q.get("userResource"))
        .filter(|v| v.is_object())
        .or(usage);
    let mut credits = None;
    let mut enterprise_resource = false;
    for candidate in [
        root,
        root.and_then(|v| v.get("data")),
        root.and_then(|v| v.pointer("/data/data")),
        quota.and_then(|v| v.get("data")),
        quota.and_then(|v| v.pointer("/data/data")),
    ]
    .into_iter()
    .flatten()
    {
        let accounts = candidate
            .get("Response")
            .or_else(|| candidate.get("response"))
            .and_then(|v| v.get("Data").or_else(|| v.get("data")))
            .and_then(|v| v.get("Accounts").or_else(|| v.get("accounts")))
            .and_then(Value::as_array);
        if let Some(label) = accounts.and_then(|items| resource_label(items, false)) {
            return Some(label.into());
        }
        if credits.is_none() {
            credits = candidate
                .get("resources")
                .and_then(Value::as_array)
                .and_then(|items| resource_label(items, true));
        }
        let data = candidate
            .get("data")
            .filter(|v| v.is_object())
            .unwrap_or(candidate);
        enterprise_resource |= data
            .get("limit_num")
            .or_else(|| data.get("limitNum"))
            .and_then(number)
            .is_some();
    }
    if let Some(label) = credits {
        return Some(label.into());
    }
    if enterprise_resource {
        return Some("FREE".into());
    }
    let raw = payment.filter(|s| !s.is_empty()).or(plan)?.to_uppercase();
    if raw.is_empty() || raw == "UNKNOWN" {
        return None;
    }
    Some(
        ["ENTERPRISE", "TRIAL", "PRO", "FREE"]
            .into_iter()
            .find(|key| raw.contains(*key))
            .map(str::to_owned)
            .unwrap_or(raw),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn codebuddy_plan_matches_the_overview_for_legacy_and_compact_resources() {
        for key in [
            "proMon",
            "proYear",
            "proMonPlus",
            "youth",
            "advanced",
            "flagship",
        ] {
            let code = package_code(key);
            assert_eq!(package_key(code), Some(key));
            let quota = json!({"userResource":{"data":{"Response":{"Data":{"Accounts":[
                {"PackageCode":package_code("gift"), "Status":0},
                {"PackageCode":code,"Status":"3"}
            ]}}}}});
            let credits = json!({"data":{"resources":[{"commodity_code":code}]}});
            for raw in [&quota, &credits] {
                assert_eq!(
                    display_label(None, Some(raw), None, None, Some("FREE")).as_deref(),
                    Some("PRO"),
                    "{key}"
                );
            }
        }
    }

    #[test]
    fn codebuddy_plan_respects_enterprise_and_resource_priority() {
        let enterprise = json!({"type":"Ultimate"});
        let trial = json!({"data":{"resources":[
            {"PackageCode":package_code("proMon"), "Status":2},
            {"PackageCode":package_code("gift"),"status":0}
        ]}});
        let expired =
            json!({"data":{"resources":[{"PackageCode":package_code("advanced"),"Status":1}]}});
        assert_eq!(
            display_label(Some(&enterprise), None, Some(&trial), None, None).as_deref(),
            Some("ENTERPRISE")
        );
        assert_eq!(
            display_label(None, None, Some(&trial), None, Some("pro")).as_deref(),
            Some("TRIAL")
        );
        assert_eq!(
            display_label(None, Some(&expired), None, None, Some("pro")).as_deref(),
            Some("FREE")
        );
        assert_eq!(
            display_label(None, None, None, Some("pro_trial"), Some("pro")).as_deref(),
            Some("TRIAL")
        );
        assert_eq!(display_label(None, None, None, None, None), None);
    }
}
