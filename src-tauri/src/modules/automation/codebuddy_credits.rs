use crate::models::codebuddy::CodebuddyAccount;
use crate::modules::codebuddy_cn_oauth::{user_resource_items, wrap_enterprise_usage_as_resource};
use crate::modules::web_report::{pick_number_in_item, pick_string_in_item};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime};
use serde::Serialize;
use serde_json::{json, Map, Value};

const EXPIRING_WITHIN_HOURS: i64 = 24;
const HOUR_MS: i64 = 3_600_000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CreditPackage {
    pub(super) code: Option<String>,
    pub(super) name: Option<String>,
    pub(super) total: Option<f64>,
    pub(super) remaining: Option<f64>,
    pub(super) unlimited: bool,
    reset_date: Option<String>,
    pub(super) reset_at_ms: Option<i64>,
    pub(super) expires_at_ms: Option<i64>,
    expiring_soon: Option<bool>,
}

pub(super) fn credit_data(
    account: &CodebuddyAccount,
    now_ms: i64,
    include_packages: bool,
) -> Value {
    let sources = [
        account
            .quota_raw
            .as_ref()
            .and_then(|raw| raw.get("userResource")),
        account.usage_raw.as_ref(),
        account.quota_raw.as_ref(),
    ];
    let wrapped_enterprise;
    let items = match sources
        .iter()
        .flatten()
        .find_map(|raw| user_resource_items(raw).or_else(|| raw.get("resources")?.as_array()))
    {
        Some(items) => items,
        None => {
            wrapped_enterprise = sources
                .into_iter()
                .flatten()
                .find_map(|raw| wrap_enterprise_usage_as_resource(raw).ok());
            let Some(items) = wrapped_enterprise.as_ref().and_then(user_resource_items) else {
                return Value::Null;
            };
            items
        }
    };
    if !items.is_empty() && items.iter().all(|item| !item.is_object()) {
        return Value::Null;
    }

    let horizon_ms = now_ms + EXPIRING_WITHIN_HOURS * HOUR_MS;
    let packages: Vec<_> = items
        .iter()
        .filter_map(Value::as_object)
        .filter_map(|item| parse_package(item, now_ms, horizon_ms))
        .collect();
    let malformed = items.iter().any(|item| !item.is_object());
    let unlimited = packages.iter().any(|package| package.unlimited);
    let remaining = (!unlimited && !malformed)
        .then(|| {
            packages
                .iter()
                .map(|package| package.remaining)
                .sum::<Option<f64>>()
        })
        .flatten();
    let expiring: f64 = packages
        .iter()
        .filter(|package| package.expiring_soon == Some(true))
        .filter_map(|package| package.remaining)
        .sum();
    let unknown_expiry = malformed
        || packages
            .iter()
            .any(|package| package.expiring_soon.is_none());
    let has_expiring = if expiring > 0.0 {
        Some(true)
    } else {
        (!unknown_expiry).then_some(false)
    };
    let next_expiry = packages
        .iter()
        .filter(|package| {
            !package.unlimited && package.remaining.is_some_and(|amount| amount > 0.0)
        })
        .filter_map(|package| package.expires_at_ms)
        .min();

    json!({
        "remainingCredits": remaining,
        "unlimited": unlimited,
        "hasExpiringCredits": has_expiring,
        "expiringCredits": (!unknown_expiry || expiring > 0.0).then_some(expiring),
        "expiringWithinHours": EXPIRING_WITHIN_HOURS,
        "expiryComplete": !unknown_expiry,
        "nextExpiryAtMs": next_expiry,
        "packages": include_packages.then_some(packages),
    })
}

pub(super) fn parse_package(item: &Map<String, Value>, now_ms: i64, horizon_ms: i64) -> Option<CreditPackage> {
    let amount = |keys: &[&str]| pick_number_in_item(item, keys).filter(|value| value.is_finite());
    let daily_slice = (amount(&["CapacityType"]) == Some(4.0))
        .then(|| {
            item.get("SlicePeriodUsageDetails")?
                .as_array()?
                .first()?
                .as_object()
        })
        .flatten();
    let (total, remaining) = if let Some(slice) = daily_slice {
        (
            pick_number_in_item(slice, &["SlicePeriodCapacitySizePrecise"]),
            pick_number_in_item(slice, &["SlicePeriodCapacityRemainPrecise"]),
        )
    } else {
        (
            amount(&[
                "CycleCapacitySizePrecise",
                "CycleCapacitySize",
                "CapacitySizePrecise",
                "CapacitySize",
                "total",
                "limit_num",
                "limitNum",
            ]),
            amount(&[
                "CycleCapacityRemainPrecise",
                "CycleCapacityRemain",
                "CapacityRemainPrecise",
                "CapacityRemain",
                "remaining",
                "remain",
            ]),
        )
    };
    let unlimited = ["Unlimited", "unlimited"]
        .iter()
        .any(|key| item.get(*key).and_then(Value::as_bool) == Some(true))
        || total == Some(-1.0);
    if !unlimited
        && amount(&["Status", "status"]).is_some_and(|status| status != 0.0 && status != 3.0)
    {
        return None;
    }

    let code = pick_string_in_item(
        item,
        &[
            "PackageCode",
            "commodity_code",
            "commodityCode",
            "package_code",
            "packageCode",
        ],
    );
    let name = pick_string_in_item(
        item,
        &["PackageName", "name", "package_name", "packageName"],
    )
    .or_else(|| code.clone());
    let date = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| item.get(*key).and_then(timestamp_ms))
    };
    let cycle_end = date(&["CycleEndTime", "cycle_end_time", "cycleEndTime"]);
    // Only known gift/add-on packages use the cycle end as an expiry fallback.
    let temporary = matches!(
        code.as_deref(),
        Some(
            "TCACA_code_007_nzdH5h4Nl0"
                | "TCACA_code_029_6wCGEWquYy"
                | "TCACA_code_030_BjSt89qTvr"
                | "TCACA_code_009_0XmEQc2xOf"
                | "TCACA_code_036_lupO5WgNdG"
                | "TCACA_code_038_OhvqZtiPKr"
        )
    );
    let expires_at_ms = date(&["DeductionEndTime", "ExpiredTime", "expire_at", "expireAt"])
        .or_else(|| if temporary { cycle_end } else { None });
    if !unlimited && expires_at_ms.is_some_and(|expires| expires <= now_ms) {
        return None;
    }
    let reset_at_ms =
        date(&["CycleResetTime", "cycle_reset_time", "cycleResetTime"]).or_else(|| {
            cycle_end
                .filter(|end| Some(*end) != expires_at_ms)
                .map(|end| end + 1_000)
        });
    let remaining = remaining.filter(|value| value.is_finite()).map(|value| {
        if unlimited {
            value
        } else {
            value.max(0.0)
        }
    });
    let expiring_soon = match (remaining, expires_at_ms) {
        _ if unlimited => Some(false),
        (Some(0.0), _) => Some(false),
        (_, Some(expires)) if expires > horizon_ms => Some(false),
        (Some(amount), Some(_)) => Some(amount > 0.0),
        (_, None) if reset_at_ms.is_some() && !temporary => Some(false),
        _ => None,
    };
    Some(CreditPackage {
        code,
        name,
        total: total.filter(|value| value.is_finite()),
        remaining,
        unlimited,
        reset_date: pick_string_in_item(item, &["CycleEndTime", "ExpiredTime"]),
        reset_at_ms,
        expires_at_ms,
        expiring_soon,
    })
}

fn timestamp_ms(value: &Value) -> Option<i64> {
    let text = value.as_str().map(str::trim);
    if let Some(number) = value.as_f64().or_else(|| text?.parse().ok()) {
        if !number.is_finite() || number <= 0.0 {
            return None;
        }
        let milliseconds = if number < 1_000_000_000_000.0 {
            number * 1000.0
        } else {
            number
        };
        return DateTime::from_timestamp_millis(milliseconds as i64)
            .map(|date| date.timestamp_millis());
    }
    let iso = text?.replacen(' ', "T", 1);
    if let Ok(date) = DateTime::parse_from_rfc3339(&iso) {
        return Some(date.timestamp_millis());
    }
    if let Ok(date) = NaiveDateTime::parse_from_str(&iso, "%Y-%m-%dT%H:%M:%S%.f") {
        return date
            .and_local_timezone(Local)
            .single()
            .map(|date| date.timestamp_millis());
    }
    NaiveDate::parse_from_str(&iso, "%Y-%m-%d")
        .ok()?
        .and_hms_opt(0, 0, 0)
        .map(|date| date.and_utc().timestamp_millis())
}
