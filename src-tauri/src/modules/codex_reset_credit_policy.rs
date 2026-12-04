//! Strict redemption policy, separate from the permissive display/history parser.
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub(crate) enum ResetCreditConsumeError {
    Unauthorized(String),
    Rejected(String),
    Unconfirmed(String),
}

impl ResetCreditConsumeError {
    pub(crate) fn into_message(self) -> String {
        match self {
            Self::Unauthorized(message) | Self::Rejected(message) | Self::Unconfirmed(message) => {
                message
            }
        }
    }

    pub(crate) fn from_http_status(status: u16, code: Option<&str>, message: String) -> Self {
        match status {
            401 => Self::Unauthorized(message),
            400 | 404 | 422 => Self::Rejected(message),
            409 if matches!(
                code,
                Some(
                    "selected_credit_unavailable"
                        | "credit_unavailable"
                        | "credit_expired"
                        | "credit_not_available"
                        | "credit_not_found"
                        | "invalid_credit"
                        | "credit_already_used"
                        | "credit_already_consumed"
                        | "no_credit"
                )
            ) =>
            {
                Self::Rejected(message)
            }
            _ => Self::Unconfirmed(message),
        }
    }
}

impl From<String> for ResetCreditConsumeError {
    fn from(message: String) -> Self {
        Self::Unconfirmed(message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResetCreditCandidate {
    pub(crate) id: String,
    pub(crate) expires_at: Option<i64>,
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

/// Unknown states are not spendable. Ambiguous or malformed metadata aborts
/// selection rather than silently skipping a potentially earlier card.
pub(crate) fn parse_candidates(payload: &Value) -> Result<Vec<ResetCreditCandidate>, ()> {
    let root = payload.get("credits");
    let nested = payload.get("data").and_then(|data| data.get("credits"));
    if root.is_some() && nested.is_some() && root != nested {
        return Err(());
    }
    let records = root.or(nested).and_then(Value::as_array).ok_or(())?;
    let mut seen = HashMap::new();
    let mut candidates = Vec::new();
    for raw_record in records {
        let record = raw_record.as_object().ok_or(())?;
        let status = consistent(record, &["status", "state"], |value| {
            value
                .as_str()
                .map(|status| status.trim().to_ascii_lowercase())
                .ok_or(())
        })?;
        let id = consistent(record, &["id", "credit_id", "creditId"], |value| {
            value
                .as_str()
                .filter(|id| !id.is_empty() && id.trim() == *id)
                .map(str::to_owned)
                .ok_or(())
        })?;
        let expires_at = consistent(record, &["expires_at", "expire_at", "expiresAt"], |value| {
            if value.is_null() {
                Ok(None)
            } else {
                super::parse_reset_credit_timestamp_value(Some(value))
                    .map(Some)
                    .ok_or(())
            }
        })?
        .flatten();
        if let Some(id) = id.as_deref() {
            // A duplicate's state may be redeemed, so check before filtering.
            if let Some(previous) = seen.insert(id.to_owned(), raw_record) {
                if previous != raw_record {
                    return Err(());
                }
                continue;
            }
        }
        if status.as_deref() != Some("available") {
            continue;
        }
        candidates.push(ResetCreditCandidate {
            id: id.ok_or(())?,
            expires_at,
        });
    }
    Ok(candidates)
}

pub(crate) fn live_candidates(
    candidates: &[ResetCreditCandidate],
    now: i64,
) -> impl Iterator<Item = &ResetCreditCandidate> {
    candidates
        .iter()
        .filter(move |credit| credit.expires_at.is_none_or(|expiry| expiry > now))
}

pub(crate) fn ordered_credit_ids(candidates: &[ResetCreditCandidate], now: i64) -> Vec<String> {
    let mut live: Vec<_> = live_candidates(candidates, now).collect();
    live.sort_unstable_by(|a, b| {
        (a.expires_at.is_none(), a.expires_at, &a.id).cmp(&(
            b.expires_at.is_none(),
            b.expires_at,
            &b.id,
        ))
    });
    live.into_iter().map(|credit| credit.id.clone()).collect()
}

/// None is reserved for replaying a saved legacy request. Never turn a corrupt
/// Some("") into an untargeted redemption.
pub(crate) fn consume_body(request_id: &str, credit_id: Option<&str>) -> Result<Value, ()> {
    let mut body = json!({ "redeem_request_id": request_id });
    if let Some(id) = credit_id {
        if id.is_empty() || id.trim() != id {
            return Err(());
        }
        body["credit_id"] = Value::String(id.into());
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selected(value: Value, now: i64) -> Result<Option<String>, ()> {
        Ok(ordered_credit_ids(&parse_candidates(&value)?, now)
            .into_iter()
            .next())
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
    fn conflicting_duplicate_card_metadata_is_rejected() {
        assert!(parse_candidates(&json!({"credits":[
            {"id":"same","status":"available","expires_at":200},
            {"id":"same","status":"available","expires_at":300}
        ]}))
        .is_err());
    }

    #[test]
    fn conflicting_aliases_and_payload_locations_are_rejected() {
        for record in [
            json!({"id":"a","credit_id":"b","status":"available"}),
            json!({"id":"a","status":"available","state":"redeemed"}),
            json!({"id":"a","status":"available","expires_at":300,"expiresAt":150}),
            json!({"id":"a","status":"available","expires_at":null,"expiresAt":150}),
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
        }
    }
}
