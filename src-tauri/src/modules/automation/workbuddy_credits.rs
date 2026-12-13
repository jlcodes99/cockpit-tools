//! Shared WorkBuddy credit projection for local automation and web reports.
use super::codebuddy_credits::parse_package;
use crate::models::workbuddy::WorkbuddyAccount;
use crate::modules::web_report::{pick_number_in_item, pick_string_in_item};
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Credits {
    pub(crate) remaining_credits: Option<f64>,
    pub(crate) packages: Vec<Package>,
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
    let international = account.id.starts_with("workbuddy_ai_");
    let mut base: Option<(u8, bool, Package)> = None;
    let mut packages = Vec::new();
    for item in items.into_iter().flatten().filter_map(Value::as_object) {
        let Some(raw) = parse_package(item, now, now) else {
            continue;
        };
        if raw.unlimited || (raw.total.is_none() && raw.remaining.is_none()) {
            continue;
        }
        let code = raw.code.as_deref().unwrap_or_default();
        let priority = base_priority(code, international);
        let kind = group(code, international);
        let expiry = matches!(kind, Some("benefit" | "addon"));
        let package = Package {
            name: kind
                .map(str::to_owned)
                .or(raw.name)
                .unwrap_or_else(|| "Package".into()),
            group: kind,
            total: raw.total,
            remaining: raw.remaining,
            reset_at_ms: if expiry { None } else { raw.reset_at_ms },
            expires_at_ms: if expiry || kind.is_none() {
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
    let remaining_credits = summary_total.or_else(|| {
        // Without details, these rows came from the incomplete summary itself.
        if items.is_none() || packages.is_empty() {
            return None;
        }
        packages.iter().map(|p| p.remaining).sum::<Option<f64>>()
    });
    Credits {
        remaining_credits,
        packages,
    }
}
