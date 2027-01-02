//! Shared WorkBuddy credit projection for local automation and web reports.
use super::codebuddy_credits::parse_package;
use crate::models::codex_local_access::WorkbuddyCliCreditGroup;
use crate::models::workbuddy::WorkbuddyAccount;
use crate::modules::web_report::{pick_number_in_item, pick_string_in_item};
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Credits {
    pub(crate) remaining_credits: Option<f64>,
    pub(crate) packages: Vec<Package>,
    // Keep lot amounts separate from the grouped web projection: an
    // expiry on one reward must never be applied to the entire group.
    #[serde(skip)]
    pub(crate) expirations: Vec<(i64, f64)>,
    #[serde(skip)]
    expiry_complete: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct CreditSnapshot {
    pub plan_type: Option<String>,
    pub remaining: f64,
    pub groups: Vec<WorkbuddyCliCreditGroup>,
    pub expirations: Vec<(i64, f64)>,
    pub expiry_complete: bool,
}

/// Parse only the result of the private billing query; no account, login
/// material or provider-specific response survives into the CLI cache.
pub(crate) fn from_cli_resource(resource: &Value, now_ms: i64) -> Option<CreditSnapshot> {
    if !matches!(resource.get("code")?.as_i64(), Some(0 | 200))
        || !resource.get("data")?.is_object()
    {
        return None;
    }
    let credits = project(&[Some(resource)], now_ms, false);
    let remaining = credits.remaining_credits?;
    let groups = credits
        .packages
        .into_iter()
        .filter_map(|package| {
            let left = package.remaining?;
            // As with expiry lots, a zero summary supersedes stale positive details.
            if !left.is_finite() || (remaining == 0.0 && left > 0.0) {
                return None;
            }
            Some(WorkbuddyCliCreditGroup {
                kind: package.group?,
                remaining: left.max(0.0),
                total: package.total.filter(|n| n.is_finite() && *n >= 0.0),
                reset_at_ms: package.reset_at_ms,
                expires_at_ms: package.expires_at_ms,
            })
        })
        .collect();
    Some(CreditSnapshot {
        plan_type: crate::modules::codebuddy_plan::display_label(None, None, Some(resource), None, None),
        remaining,
        groups,
        expirations: credits.expirations,
        expiry_complete: credits.expiry_complete,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Package {
    pub(crate) name: String,
    pub(crate) group: Option<&'static str>,
    pub(crate) total: Option<f64>,
    pub(crate) remaining: Option<f64>,
    pub(crate) reset_at_ms: Option<i64>,
    pub(crate) expires_at_ms: Option<i64>,
    reset_date: Option<String>,
}

fn base_priority(code: &str, international: bool) -> Option<u8> {
    // Same precedence as getWorkbuddyCredits. Only one base subscription applies.
    match code {
        "TCACA_code_043_6oIkxT7Z0S" => Some(6),
        "TCACA_code_027_0FCGVA6vSa" => Some(5),
        "TCACA_code_026_BaESVICNoi" => Some(4),
        "TCACA_code_002_AkiJS3ZHF5" | "TCACA_code_003_FAnt7lcmRT" | "TCACA_code_005_maRGyrHhw1" => {
            Some(3)
        }
        "TCACA_code_023_4xbGhMrE6q" => Some(2),
        "TCACA_code_039_KRcQj7wUat" | "TCACA_code_040_mi9rCYg46x" => Some(u8::from(international)),
        "TCACA_code_008_cfWoLwvjU4" if !international => Some(0),
        "TCACA_code_035_ArVxJcGDsm" => Some(0),
        _ => None,
    }
}

fn group(code: &str, international: bool) -> Option<&'static str> {
    if base_priority(code, international).is_some() {
        return Some("planBase");
    }
    match code {
        "TCACA_code_028_NtpWi0jzXs" | "TCACA_code_037_WxOD3MpI2o" => Some("planBonus"),
        "TCACA_code_007_nzdH5h4Nl0" | "TCACA_code_029_6wCGEWquYy" | "TCACA_code_030_BjSt89qTvr" => {
            Some("benefit")
        }
        "TCACA_code_008_cfWoLwvjU4" | "TCACA_code_006_DbXS0lrypC" if international => {
            Some("benefit")
        }
        "TCACA_code_009_0XmEQc2xOf" | "TCACA_code_036_lupO5WgNdG" | "TCACA_code_038_OhvqZtiPKr" => {
            Some("addon")
        }
        _ => None,
    }
}

fn add_package(packages: &mut Vec<Package>, package: Package) {
    if let Some(target) = packages
        .iter_mut()
        .find(|row| package.group.is_some() && row.group == package.group)
    {
        target.total = target.total.zip(package.total).map(|(a, b)| a + b);
        target.remaining = target.remaining.zip(package.remaining).map(|(a, b)| a + b);
        target.expires_at_ms = target
            .expires_at_ms
            .into_iter()
            .chain(package.expires_at_ms)
            .min();
        target.reset_at_ms = target
            .reset_at_ms
            .into_iter()
            .chain(package.reset_at_ms)
            .min();
    } else {
        packages.push(package);
    }
}

pub(crate) fn read(account: &WorkbuddyAccount, now: i64) -> Credits {
    let roots = [
        account
            .quota_raw
            .as_ref()
            .and_then(|v| v.get("userResource")),
        account.usage_raw.as_ref(),
        account.quota_raw.as_ref(),
    ];
    project(&roots, now, account.id.starts_with("workbuddy_ai_"))
}

fn project(roots: &[Option<&Value>], now: i64, international: bool) -> Credits {
    let find = |paths: &[&str]| {
        roots.iter().flatten().find_map(|root| {
            paths.iter().find_map(|path| {
                root.pointer(path)?
                    .as_array()
                    .filter(|list| !list.is_empty())
            })
        })
    };
    let summary = find(&[
        "/data/resourceSummary/Packages",
        "/resourceSummary/Packages",
    ]);
    let items = find(&[
        "/data/Response/Data/Accounts",
        "/data/data/Response/Data/Accounts",
        "/Response/Data/Accounts",
        "/data/resources",
        "/data/data/resources",
        "/resources",
    ]);
    let mut base: Option<(u8, bool, Package)> = None;
    let mut packages = Vec::new();
    let mut expirations = Vec::new();
    let mut complete_details = true;
    let mut expiry_complete = items.is_some();
    let mut seen = std::collections::HashSet::new();
    for entry in items.into_iter().flatten() {
        let Some(item) = entry.as_object() else {
            complete_details = false;
            continue;
        };
        // Match the resource API's paid/free page merge. Anonymous grants
        // can share package code, amount and date while being distinct.
        if let Some(id) = item
            .get("ResourceId")
            .and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| v.as_u64().map(|n| n.to_string()))
            })
            .filter(|id| !id.is_empty())
        {
            if !seen.insert(id) {
                continue;
            }
        }
        let Some(raw) = parse_package(item, now, now) else {
            continue;
        };
        if raw.unlimited || (raw.total.is_none() && raw.remaining.is_none()) {
            complete_details = false;
            continue;
        }
        let code = raw.code.as_deref().unwrap_or_default();
        let priority = base_priority(code, international);
        let kind = group(code, international);
        let expiry = matches!(kind, Some("benefit" | "addon"));
        let spent = pick_number_in_item(item, &["Status", "status"]) == Some(3.0);
        let remaining = if spent { Some(0.0) } else { raw.remaining };
        let usable_expiry = raw
            .expires_at_ms
            .filter(|&end| end > now && remaining.is_some_and(|n| n > 0.0));
        if expiry {
            if remaining.is_none()
                || (remaining.is_some_and(|n| n > 0.0) && usable_expiry.is_none())
            {
                expiry_complete = false;
            }
            if let (Some(end), Some(left)) = (usable_expiry, remaining) {
                expirations.push((end, left));
            }
        }
        let package = Package {
            name: kind
                .map(str::to_owned)
                .or(raw.name)
                .unwrap_or_else(|| "Package".into()),
            group: kind,
            total: raw.total,
            remaining,
            reset_at_ms: if expiry { None } else { raw.reset_at_ms },
            expires_at_ms: if expiry {
                usable_expiry
            } else if kind.is_none() {
                raw.expires_at_ms
            } else {
                None
            },
            reset_date: None,
        };
        if let Some(rank) = priority {
            let usable = package.total == Some(0.0) || package.remaining.is_some_and(|v| v > 0.0);
            if base
                .as_ref()
                .is_none_or(|(r, u, other)| (rank, usable, package.total) > (*r, *u, other.total))
            {
                base = Some((rank, usable, package));
            }
        } else {
            add_package(&mut packages, package);
        }
    }
    if let Some((_, _, package)) = base {
        packages.insert(0, package);
    }
    // The summary describes the same packages. Never add it to the details.
    let mut summary_total = summary.map(|_| 0.0);
    for row in summary.into_iter().flatten() {
        let left = row
            .as_object()
            .and_then(|item| pick_number_in_item(item, &["CycleRemainCapacity"]))
            .filter(|n| n.is_finite())
            .map(|n| n.max(0.0));
        summary_total = summary_total.zip(left).map(|(a, b)| a + b);
        if items.is_some() {
            continue;
        }
        let (Some(item), Some(remaining)) = (row.as_object(), left) else {
            continue;
        };
        let code = pick_string_in_item(item, &["PackageCode"]);
        let kind = group(code.as_deref().unwrap_or_default(), international);
        add_package(
            &mut packages,
            Package {
                name: kind
                    .map(str::to_owned)
                    .or_else(|| pick_string_in_item(item, &["PackageName"]))
                    .or(code)
                    .unwrap_or_else(|| "Package".into()),
                group: kind,
                total: pick_number_in_item(item, &["CycleTotalCapacity"]),
                remaining: Some(remaining),
                reset_at_ms: None,
                expires_at_ms: None,
                reset_date: None,
            },
        );
    }
    for package in &mut packages {
        package.reset_date = package
            .expires_at_ms
            .or(package.reset_at_ms)
            .and_then(chrono::DateTime::from_timestamp_millis)
            .map(|t| t.to_rfc3339());
    }
    let remaining_credits = summary_total
        .or_else(|| {
            // Without details, these rows came from the incomplete summary itself.
            if !complete_details || items.is_none() || packages.is_empty() {
                return None;
            }
            packages.iter().map(|p| p.remaining).sum::<Option<f64>>()
        })
        .filter(|value| value.is_finite());
    if remaining_credits == Some(0.0) {
        // A complete zero summary wins over stale positive detail records.
        expirations.clear();
    }
    expirations.sort_unstable_by_key(|lot| lot.0);
    Credits {
        remaining_credits,
        packages,
        expirations,
        expiry_complete: remaining_credits == Some(0.0) || (expiry_complete && complete_details),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: i64 = 1_900_000_000_000;
    const GIFT: &str = "TCACA_code_029_6wCGEWquYy";
    const ADDON: &str = "TCACA_code_038_OhvqZtiPKr";
    const BASE: &str = "TCACA_code_008_cfWoLwvjU4";

    #[test]
    fn workbuddy_cli_groups_report_only_known_billing_fields_without_inflating_the_total() {
        let mut data = json!({"code":0,"data":{
            "resourceSummary":{"Packages":[{"CycleRemainCapacity":"84.75"}]},
            "resources":[
                {"PackageCode":BASE,"CycleCapacitySizePrecise":"100","CycleCapacityRemainPrecise":"60"},
                {"PackageCode":GIFT,"CycleCapacityRemainPrecise":12,"ExpiredTime":NOW+2000},
                {"PackageCode":GIFT,"CycleCapacityRemainPrecise":2.75,"ExpiredTime":NOW+1000},
                {"PackageCode":"unknown","PackageName":"private-name","CycleCapacityRemainPrecise":10}
            ]
        }});
        let snapshot = from_cli_resource(&data, NOW).unwrap();
        assert_eq!(snapshot.remaining, 84.75);
        let groups = serde_json::to_value(&snapshot.groups).unwrap();
        assert_eq!(groups, json!([
            {"kind":"planBase","remaining":60.0,"total":100.0,"resetAtMs":null,"expiresAtMs":null},
            {"kind":"benefit","remaining":14.75,"total":null,"resetAtMs":null,"expiresAtMs":NOW+1000}
        ]));
        data["data"]["resourceSummary"]["Packages"][0]["CycleRemainCapacity"] = json!(0);
        assert!(from_cli_resource(&data, NOW).unwrap().groups.is_empty());
    }

    #[test]
    fn workbuddy_cli_uses_positive_lots_not_the_whole_group_or_monthly_reset() {
        let data = json!({"code":0,"data":{
            "resourceSummary":{"Packages":[{"CycleRemainCapacity":"552.70"}]},
            "resources":[
                {"PackageCode":BASE, "CycleCapacityRemainPrecise":"500", "CycleResetTime": NOW+1, "CycleEndTime": NOW+2},
                {"PackageCode":GIFT, "Status":0, "CycleCapacityRemainPrecise":"0", "DeductionEndTime": NOW+3},
                {"PackageCode":GIFT, "Status":3, "CycleCapacityRemainPrecise":"8", "ExpiredTime": NOW+4},
                {"PackageCode":GIFT, "Status":2, "CycleCapacityRemainPrecise":"9", "ExpiredTime": NOW+5},
                {"PackageCode":GIFT, "Status":0, "CycleCapacityRemainPrecise":"999", "ExpiredTime": NOW},
                {"PackageCode":GIFT, "Status":0, "CycleCapacityRemainPrecise":"32.50", "ExpiredTime": NOW+172_800_000},
                {"PackageCode":GIFT, "Status":0, "CycleCapacityRemainPrecise":"19.95", "CycleCapacityRemain":20,
                    "DeductionEndTime":NOW+42_000, "ExpiredTime":NOW+6},
                {"PackageCode":ADDON, "CapacityType":4, "CycleCapacityRemainPrecise":"900", "CycleEndTime":NOW+86_400_000,
                    "SlicePeriodUsageDetails":[{"SlicePeriodCapacityRemainPrecise":"0.25"}]}
            ]
        }});
        let snapshot = from_cli_resource(&data, NOW).unwrap();
        assert_eq!(snapshot.remaining, 552.70);
        assert_eq!(
            snapshot.expirations,
            [
                (NOW + 42_000, 19.95),
                (NOW + 86_400_000, 0.25),
                (NOW + 172_800_000, 32.50)
            ]
        );
        let later = from_cli_resource(&data, NOW + 86_400_000).unwrap();
        assert_eq!(later.expirations, [(NOW + 172_800_000, 32.50)]);
    }

    #[test]
    fn workbuddy_cli_merges_only_identified_duplicates_and_honors_zero() {
        let lot =
            json!({"PackageCode": GIFT, "CycleCapacityRemainPrecise":"3.25", "ExpiredTime": NOW+1});
        let mut data = json!({"code":0,"data":{
            "resourceSummary":{"Packages":[{"CycleRemainCapacity":"10"},{}]},
            "resources":[lot,lot,lot,lot]
        }});
        data["data"]["resources"][0]["ResourceId"] = json!(42);
        data["data"]["resources"][1]["ResourceId"] = json!("42");
        let snapshot = from_cli_resource(&data, NOW).unwrap();
        assert_eq!(snapshot.remaining, 9.75);
        assert_eq!(snapshot.expirations.len(), 3);
        data["data"]["resourceSummary"]["Packages"] = json!([{"CycleRemainCapacity":"0"}]);
        let empty = from_cli_resource(&data, NOW).unwrap();
        assert_eq!(empty.remaining, 0.0);
        assert!(empty.expirations.is_empty());
    }

    #[test]
    fn workbuddy_summary_balance_does_not_invent_zero_expiring_credits() {
        let summary =
            json!({"code":0,"data":{"resourceSummary":{"Packages":[{"CycleRemainCapacity":7}]}}});
        let value = from_cli_resource(&summary, NOW).unwrap();
        assert_eq!(value.remaining, 7.0);
        assert!(value.plan_type.is_none());
        assert!(!value.expiry_complete);
    }

    #[test]
    fn workbuddy_cli_plan_comes_from_verified_package_codes_not_the_credit_amount() {
        for (package, plan) in [("freeMon", "FREE"), ("proMon", "PRO"), ("gift", "TRIAL")] {
            let raw = json!({"code":0,"data":{
                "resourceSummary":{"Packages":[{"CycleRemainCapacity":7}]},
                "resources":[{"PackageCode":crate::modules::codebuddy_plan::package_code(package), "Status":0}]
            }});
            let row = from_cli_resource(&raw, NOW).unwrap();
            assert_eq!(row.remaining, 7.0);
            assert_eq!(row.plan_type.as_deref(), Some(plan));
        }
    }

    #[test]
    fn workbuddy_cli_rejects_missing_incomplete_or_error_responses() {
        for data in [
            json!(null),
            json!({"code":401,"data":{"resourceSummary":{"Packages":[{"CycleRemainCapacity":8}]}}}),
            json!({"code":0,"data":{"resources":[]}}),
            json!({"code":0,"data":{"resourceSummary":{"Packages":[{"CycleRemainCapacity":1},{}]}}}),
            json!({"code":0,"data":{"resources":[{"PackageCode":GIFT, "remaining":4},{}]}}),
        ] {
            assert!(from_cli_resource(&data, NOW).is_none());
        }
    }
}
