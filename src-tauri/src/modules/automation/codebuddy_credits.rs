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
struct CreditPackage {
    code: Option<String>,
    name: Option<String>,
    total: Option<f64>,
    remaining: Option<f64>,
    unlimited: bool,
    reset_date: Option<String>,
    reset_at_ms: Option<i64>,
    expires_at_ms: Option<i64>,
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

fn parse_package(item: &Map<String, Value>, now_ms: i64, horizon_ms: i64) -> Option<CreditPackage> {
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

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn account(usage_raw: Value) -> CodebuddyAccount {
        serde_json::from_value(json!({
            "id": "account", "email": "account@example.test", "access_token": "fixture-secret",
            "usage_raw": usage_raw, "created_at": 0, "last_used": 0,
        }))
        .unwrap()
    }

    #[test]
    fn modern_credits_exclude_expired_amounts_and_distinguish_cycle_resets() {
        let horizon = NOW + 24 * HOUR_MS;
        let account = account(json!({"data":{"resources":[
            {"PackageCode":"TCACA_code_002_AkiJS3ZHF5", "CycleEndTime": NOW + HOUR_MS,
                "CycleCapacitySizePrecise":"100", "CycleCapacityRemainPrecise":"40", "Status":0},
            {"commodity_code":"promo", "remaining":"7.5", "expire_at":horizon / 1000,
                "api_key":"fixture-secret"},
            {"PackageCode":"TCACA_code_009_0XmEQc2xOf", "CapacityRemain":2, "CycleEndTime":NOW+2*HOUR_MS},
            {"commodityCode":"later", "remaining":5, "expireAt":horizon + 1},
            {"commodityCode":"expired", "remaining":900, "expireAt":NOW},
            {"PackageCode":"refunded", "CapacityRemain":900, "Status":1},
            {"PackageCode":"depleted", "CapacityRemain":0, "Status":3},
        ]}}));
        let data = credit_data(&account, NOW, true);
        assert_eq!(data["remainingCredits"], 54.5);
        assert_eq!(data["expiringCredits"], 9.5);
        assert_eq!(data["hasExpiringCredits"], true);
        assert_eq!(data["expiryComplete"], true);
        assert_eq!(data["nextExpiryAtMs"], NOW + 2 * HOUR_MS);
        assert_eq!(data["packages"][0]["resetAtMs"], NOW + HOUR_MS + 1_000);
        assert!(data["packages"][0]["expiresAtMs"].is_null());
        assert!(!data.to_string().contains("fixture-secret"));
        assert!(credit_data(&account, NOW, false)["packages"].is_null());
    }

    #[test]
    fn legacy_daily_slices_and_unlimited_or_missing_data_remain_distinct() {
        let daily = account(json!({"data":{"Response":{"Data":{"Accounts":[
            {"CapacityType":4, "CycleCapacityRemainPrecise":"110", "Status":0,
                "SlicePeriodUsageDetails":[{"SlicePeriodCapacitySizePrecise":"25", "SlicePeriodCapacityRemainPrecise":"11"}],
                "DeductionEndTime":"invalid", "ExpiredTime":"2027-01-16T17:00:00+08:00"},
            {"PackageCode":"unknown_expiry", "CapacityRemain":5, "Status":0},
        ]}}}}));
        let data = credit_data(&daily, NOW, true);
        assert_eq!(data["remainingCredits"], 16.0);
        assert!(data["hasExpiringCredits"].is_null());
        assert_eq!(data["expiryComplete"], false);
        assert_eq!(data["packages"][0]["expiresAtMs"], NOW + 25 * HOUR_MS);

        let unlimited = account(json!({"data":{"limitNum":-1, "usedNum":0}}));
        let data = credit_data(&unlimited, NOW, false);
        assert_eq!(data["unlimited"], true);
        assert!(data["remainingCredits"].is_null());
        assert_eq!(data["hasExpiringCredits"], false);

        assert!(credit_data(&account(Value::Null), NOW, false).is_null());
        let empty = account(json!({"data":{"resources":[]}}));
        assert_eq!(credit_data(&empty, NOW, false)["remainingCredits"], 0.0);
    }
}
