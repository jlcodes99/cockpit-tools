//! Strict reset-credit selection, request shaping, and rejection classification.
//!
//! Kept separate from the permissive display parser so malformed available cards
//! never turn into spendable non-expiring candidates, while legacy/historical
//! non-available records do not block redeeming valid available cards.
#![allow(dead_code)]

use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResetCreditCandidate {
    pub(crate) id: String,
    pub(crate) expires_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SeenRecord {
    NonAvailable,
    Available(ResetCreditCandidate),
}

pub(crate) fn parse_timestamp_str(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.chars().all(|ch| ch.is_ascii_digit()) {
        let mut timestamp = trimmed.parse::<i64>().ok()?;
        if timestamp >= 1_000_000_000_000 {
            timestamp /= 1000;
        }
        return Some(timestamp);
    }

    chrono::DateTime::parse_from_rfc3339(trimmed)
        .ok()
        .map(|parsed| parsed.timestamp())
}

pub(crate) fn parse_timestamp_value(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(number) => {
            let mut timestamp = number
                .as_i64()
                .or_else(|| number.as_u64().and_then(|raw| i64::try_from(raw).ok()))?;
            if timestamp >= 1_000_000_000_000 {
                timestamp /= 1000;
            }
            Some(timestamp)
        }
        Value::String(text) => parse_timestamp_str(text),
        _ => None,
    }
}

/// Every present alias must agree after normalization. Picking the first field
/// would hide a contradictory state, card ID or expiry and make ordering unsafe.
fn consistent<T: PartialEq>(
    record: &serde_json::Map<String, Value>,
    keys: &[&str],
    parse: impl Fn(&Value) -> Result<T, ()>,
) -> Result<Option<T>, ()> {
    let mut result = None;
    for value in keys.iter().filter_map(|key| record.get(*key)) {
        let parsed = parse(value)?;
        if result.as_ref().is_some_and(|previous| previous != &parsed) {
            return Err(());
        }
        result = Some(parsed);
    }
    Ok(result)
}

/// Unknown states are not spendable. Ambiguous or malformed metadata on an
/// available card—or conflicting status/expiry for the same card ID—aborts
/// selection rather than silently skipping a potentially earlier card.
///
/// Historical records whose status is unambiguously not `available` (e.g.
/// `redeemed` or `expired`) are ignored for expiry formatting so legacy rows
/// cannot block valid available cards, while their string IDs are still tracked
/// to detect duplicate-ID state conflicts.
pub(crate) fn parse_candidates(payload: &Value) -> Result<Vec<ResetCreditCandidate>, ()> {
    let root = payload.get("credits");
    let nested = payload.get("data").and_then(|data| data.get("credits"));
    if root.is_some() && nested.is_some() && root != nested {
        return Err(());
    }
    let records = root.or(nested).and_then(Value::as_array).ok_or(())?;
    let mut seen: HashMap<String, SeenRecord> = HashMap::new();
    let mut candidates = Vec::new();

    for raw_record in records {
        let record = raw_record.as_object().ok_or(())?;
        let status = consistent(record, &["status", "state"], |value| {
            value
                .as_str()
                .map(|status| status.trim().to_ascii_lowercase())
                .ok_or(())
        })?;

        if status.as_deref() != Some("available") {
            for key in ["id", "credit_id", "creditId"] {
                if let Some(id) = record
                    .get(key)
                    .and_then(Value::as_str)
                    .filter(|id| !id.is_empty() && id.trim() == *id)
                {
                    match seen.get(id) {
                        Some(SeenRecord::Available(_)) => return Err(()),
                        Some(SeenRecord::NonAvailable) => {}
                        None => {
                            seen.insert(id.to_owned(), SeenRecord::NonAvailable);
                        }
                    }
                }
            }
            continue;
        }

        let id = consistent(record, &["id", "credit_id", "creditId"], |value| {
            value
                .as_str()
                .filter(|id| !id.is_empty() && id.trim() == *id)
                .map(str::to_owned)
                .ok_or(())
        })?
        .ok_or(())?;

        let expires_at = consistent(record, &["expires_at", "expire_at", "expiresAt"], |value| {
            if value.is_null() {
                Ok(None)
            } else {
                parse_timestamp_value(Some(value)).map(Some).ok_or(())
            }
        })?
        .flatten();

        let candidate = ResetCreditCandidate {
            id: id.clone(),
            expires_at,
        };
        match seen.get(&id) {
            Some(SeenRecord::NonAvailable) => return Err(()),
            Some(SeenRecord::Available(previous)) => {
                if previous != &candidate {
                    return Err(());
                }
                continue;
            }
            None => {
                seen.insert(id, SeenRecord::Available(candidate.clone()));
                candidates.push(candidate);
            }
        }
    }

    Ok(candidates)
}

pub(crate) fn select_earliest(candidates: &[ResetCreditCandidate], now: i64) -> Option<&str> {
    candidates
        .iter()
        .filter(|credit| credit.expires_at.is_none_or(|expiry| expiry > now))
        .min_by(|a, b| {
            // A known finite expiry always precedes a non-expiring card; ID makes
            // ties independent of the backend's list order or grant date.
            (a.expires_at.is_none(), a.expires_at, &a.id).cmp(&(
                b.expires_at.is_none(),
                b.expires_at,
                &b.id,
            ))
        })
        .map(|credit| credit.id.as_str())
}

/// `None` is reserved for replaying a saved legacy request. Never turn a corrupt
/// `Some("")` into an untargeted redemption.
pub(crate) fn consume_body(request_id: &str, credit_id: Option<&str>) -> Result<Value, ()> {
    if request_id.is_empty() || request_id.trim() != request_id {
        return Err(());
    }
    let mut body = json!({ "redeem_request_id": request_id });
    if let Some(id) = credit_id {
        if id.is_empty() || id.trim() != id {
            return Err(());
        }
        body["credit_id"] = Value::String(id.into());
    }
    Ok(body)
}

fn is_definitive_credit_conflict_code(code: &str) -> bool {
    let normalized = code.trim().to_ascii_lowercase();
    if normalized.is_empty()
        || normalized.contains("in_progress")
        || normalized.contains("redeeming")
        || normalized.contains("pending")
    {
        return false;
    }
    [
        "unavailable",
        "expired",
        "not_available",
        "not_found",
        "invalid_credit",
        "already_used",
        "already_consumed",
        "no_credit",
    ]
    .iter()
    .any(|token| normalized.contains(token))
}

/// Extracts an error/detail code from a non-2xx consume response body.
pub(crate) fn extract_consume_rejection_code(body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    for candidate in [
        value
            .get("detail")
            .and_then(|detail| detail.get("code"))
            .and_then(Value::as_str),
        value.get("detail").and_then(Value::as_str),
        value
            .get("error")
            .and_then(|error| error.get("code"))
            .and_then(Value::as_str),
        value.get("code").and_then(Value::as_str),
    ] {
        if let Some(code) = candidate.map(str::trim).filter(|code| !code.is_empty()) {
            return Some(code.to_owned());
        }
    }
    None
}

/// Classifies non-2xx HTTP responses from `/rate-limit-reset-credits/consume`.
///
/// Only responses that definitively reject the request without redeeming allow
/// clearing the persisted pending key so the account is not permanently stuck
/// replaying a dead `(request_id, credit_id)` pair. Ambiguous errors (`401`,
/// `403`, `408`, `429`, `5xx`, or in-progress `409`) must retain the pending key.
pub(crate) fn is_definitive_consume_rejection(
    status: u16,
    detail_code: Option<&str>,
    has_credit_id: bool,
) -> bool {
    match status {
        400 | 404 | 422 => true,
        409 if has_credit_id => detail_code.is_some_and(is_definitive_credit_conflict_code),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selected(value: Value, now: i64) -> Result<Option<String>, ()> {
        Ok(select_earliest(&parse_candidates(&value)?, now).map(str::to_owned))
    }

    #[test]
    fn unordered_cards_use_earliest_live_expiry_not_first_or_oldest_grant() {
        let payload = json!({"credits": [
            {"id":"late", "status":"available", "granted_at":1, "expires_at":300},
            {"id":"never", "status":"available", "expires_at":null},
            {"id":"early", "status":"available", "granted_at":99, "expires_at":200},
            {"id":"expired", "status":"available", "expires_at":100},
            {"id":"used", "status":"redeemed", "expires_at":150},
            {"id":"unknown", "status":"pending", "expires_at":110},
            {"id":"missing-status", "expires_at":101}
        ]});
        assert_eq!(selected(payload, 100), Ok(Some("early".into())));
    }

    #[test]
    fn equal_expiries_are_stable_and_no_expiry_is_last() {
        for ids in [["b", "a"], ["a", "b"]] {
            assert_eq!(
                selected(
                    json!({"credits":[
                        {"id":ids[0],"status":"available","expires_at":200},
                        {"id":ids[1],"status":"available","expires_at":200}
                    ]}),
                    100
                ),
                Ok(Some("a".into()))
            );
        }
        assert_eq!(
            selected(
                json!({"credits":[
                    {"id":"z","status":"available"},
                    {"id":"a","status":"available","expires_at":null}
                ]}),
                100
            ),
            Ok(Some("a".into()))
        );
    }

    #[test]
    fn malformed_available_cards_never_become_non_expiring_or_get_silently_skipped() {
        for expiry in [json!(""), json!("not-a-date"), json!({}), json!(true)] {
            assert!(selected(
                json!({"credits":[
                    {"id":"bad","status":"available","expires_at":expiry},
                    {"id":"valid","status":"available","expires_at":300}
                ]}),
                100
            )
            .is_err());
        }
        for id in [
            json!(""),
            json!(" "),
            json!(" card "),
            json!(12),
            Value::Null,
        ] {
            assert!(selected(json!({"credits":[{"id":id,"status":"available"}]}), 100).is_err());
        }
        assert!(parse_candidates(&json!({"available_count":1})).is_err());
        assert!(parse_candidates(&json!({"credits":[null]})).is_err());
    }

    #[test]
    fn historical_non_available_cards_with_legacy_fields_do_not_block_available_selection() {
        let payload = json!({"credits":[
            {"id":null, "status":"redeemed", "expires_at":""},
            {"id":42, "status":"expired", "expires_at":"legacy-invalid-date"},
            {"id":"old-used", "status":"redeemed", "expires_at":"not-a-date"},
            {"id":"later", "status":"available", "granted_at":1, "expires_at":500},
            {"id":"earlier", "status":"available", "granted_at":200, "expires_at":250}
        ]});
        assert_eq!(selected(payload, 100), Ok(Some("earlier".into())));
    }

    #[test]
    fn duplicate_id_spanning_available_and_non_available_is_still_rejected() {
        assert!(parse_candidates(&json!({"credits":[
            {"id":"dup","status":"redeemed","expires_at":""},
            {"id":"dup","status":"available","expires_at":300}
        ]}))
        .is_err());
        assert!(parse_candidates(&json!({"credits":[
            {"id":"dup","status":"available","expires_at":300},
            {"id":"dup","status":"redeemed","expires_at":""}
        ]}))
        .is_err());
    }

    #[test]
    fn expiry_boundary_and_empty_lists_do_not_select_a_card() {
        assert_eq!(selected(json!({"credits":[]}), 100), Ok(None));
        assert_eq!(
            selected(
                json!({"credits":[
                    {"id":"expired","status":"available","expires_at":99},
                    {"id":"boundary","status":"available","expires_at":100}
                ]}),
                100
            ),
            Ok(None)
        );
    }

    #[test]
    fn official_timestamp_formats_and_nested_payload_are_supported() {
        assert_eq!(
            selected(
                json!({"data":{"credits":[
                    {"id":"late","status":"available","expires_at":2000000000000_i64},
                    {"id":"early","status":"available","expires_at":"2030-01-01T08:00:00+08:00"}
                ]}}),
                100
            ),
            Ok(Some("early".into()))
        );
    }

    #[test]
    fn conflicting_duplicate_card_metadata_is_rejected_while_identical_duplicates_dedupe() {
        assert!(parse_candidates(&json!({"credits":[
            {"id":"same","status":"available","expires_at":200},
            {"id":"same","status":"available","expires_at":300}
        ]}))
        .is_err());
        assert_eq!(
            selected(
                json!({"credits":[
                    {"id":"same","status":"available","expires_at":200},
                    {"id":"same","status":"available","expires_at":200}
                ]}),
                100
            ),
            Ok(Some("same".into()))
        );
    }

    #[test]
    fn conflicting_aliases_and_payload_locations_are_rejected() {
        for record in [
            json!({"id":"a","credit_id":"b","status":"available"}),
            json!({"id":"a","status":"available","state":"redeemed"}),
            json!({"id":"a","status":"available","expires_at":300,"expiresAt":150}),
            json!({"id":"a","status":"available","expires_at":null,"expiresAt":150}),
            json!({"id":"a","status":123}),
        ] {
            assert!(parse_candidates(&json!({"credits":[record]})).is_err());
        }
        assert!(parse_candidates(&json!({
            "credits":[{"id":"a","status":"available"}],
            "data":{"credits":[{"id":"b","status":"available"}]}
        }))
        .is_err());
    }

    #[test]
    fn equivalent_aliases_are_normalized_before_comparison() {
        assert_eq!(
            selected(
                json!({"credits":[{
                    "id":"a","credit_id":"a","creditId":"a",
                    "status":"available","state":" AVAILABLE ",
                    "expires_at":"2030-01-01T00:00:00Z",
                    "expire_at":1893456000_i64,"expiresAt":1893456000000_i64
                }]}),
                100
            ),
            Ok(Some("a".into()))
        );
    }

    #[test]
    fn specified_card_and_legacy_request_bodies_match_the_official_contract() {
        assert_eq!(
            consume_body("request", Some("card")),
            Ok(json!({
                "redeem_request_id":"request","credit_id":"card"
            }))
        );
        assert_eq!(
            consume_body("legacy", None),
            Ok(json!({"redeem_request_id":"legacy"}))
        );
        for id in ["", " ", " card "] {
            assert!(consume_body("request", Some(id)).is_err());
            assert!(consume_body(id, Some("card")).is_err());
        }
    }

    #[test]
    fn definitive_rejection_classification_avoids_deadlock_and_preserves_ambiguous_retries() {
        for status in [400, 404, 422] {
            assert!(is_definitive_consume_rejection(status, None, true));
            assert!(is_definitive_consume_rejection(status, None, false));
        }
        assert!(is_definitive_consume_rejection(
            409,
            Some("selected_credit_unavailable"),
            true
        ));
        assert!(is_definitive_consume_rejection(
            409,
            Some("credit_expired"),
            true
        ));
        assert!(!is_definitive_consume_rejection(
            409,
            Some("selected_credit_unavailable"),
            false
        ));
        assert!(!is_definitive_consume_rejection(409, None, true));
        assert!(!is_definitive_consume_rejection(
            409,
            Some("redeem_in_progress"),
            true
        ));
        assert!(!is_definitive_consume_rejection(
            409,
            Some("credit_redeeming"),
            true
        ));
        for status in [401, 403, 408, 429, 500, 502, 503, 504] {
            assert!(!is_definitive_consume_rejection(
                status,
                Some("selected_credit_unavailable"),
                true
            ));
        }
        assert_eq!(
            extract_consume_rejection_code(r#"{"detail":"selected_credit_unavailable"}"#)
                .as_deref(),
            Some("selected_credit_unavailable")
        );
        assert_eq!(
            extract_consume_rejection_code(r#"{"detail":{"code":"credit_expired"}}"#).as_deref(),
            Some("credit_expired")
        );
        assert_eq!(
            extract_consume_rejection_code(r#"{"error":{"code":"no_credit"}}"#).as_deref(),
            Some("no_credit")
        );
        assert_eq!(
            extract_consume_rejection_code(r#"{"code":"invalid_credit"}"#).as_deref(),
            Some("invalid_credit")
        );
        assert_eq!(extract_consume_rejection_code("not-json"), None);
    }
}
