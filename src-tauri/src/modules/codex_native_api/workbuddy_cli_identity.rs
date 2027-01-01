//! Keep the official CLI's account response out of the general ACP frame
//! cache, diagnostic errors, model context and logs. Do not call authenticate:
//! that operation can start a new login and discard an existing session.
use super::Binding;
use serde::Deserialize;
use serde_json::{json, value::RawValue, Value};

pub(in super::super) const METHOD: &str = "_codebuddy.ai/getUserInfo";
pub(in super::super) const ID_PREFIX: &str = "wb_identity_";

#[derive(Deserialize)]
struct Header<'a> {
    #[serde(borrow)]
    id: Option<&'a RawValue>,
}
#[derive(Deserialize)]
struct Response {
    result: Option<Identity>,
    #[serde(default, deserialize_with = "has_error")]
    error: bool,
}

fn has_error<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Option::<serde::de::IgnoredAny>::deserialize(d)?.is_some())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Identity {
    user_info: Option<PersonalAccount>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersonalAccount {
    user_id: Option<Value>,
    enterprise_id: Option<Value>,
}

pub(in super::super) fn check(buf: &[u8], expected: &str) -> &'static str {
    let Ok(Response {
        result: Some(identity),
        error: false,
    }) = serde_json::from_slice(buf)
    else {
        return "unverified";
    };
    let Some(user) = identity.user_info else {
        return "signed_out";
    };
    if user
        .enterprise_id
        .is_some_and(|id| id.as_str().is_none_or(|v| !v.trim().is_empty()))
    {
        return "mismatch";
    }
    let uid = match user.user_id {
        Some(Value::String(id)) => id,
        Some(Value::Number(id)) if id.is_u64() => id.to_string(),
        _ => return "signed_out",
    };
    if uid.trim().is_empty() {
        return "signed_out";
    }
    if uid.trim().to_lowercase() == expected {
        "verified"
    } else {
        "mismatch"
    }
}

/// Deserialize only the identity allowlist for our own reserved request IDs.
/// Ordinary numeric/string server IDs must pass through unmodified.
pub(in super::super) fn frame(buf: &mut [u8], cli: Option<&Binding>) -> serde_json::Result<Value> {
    if let Some(cli) = cli {
        let header: Header = serde_json::from_slice(buf)?;
        if let Some(id) = header
            .id
            .and_then(|v| serde_json::from_str::<String>(v.get()).ok())
            .filter(|id| id.starts_with(ID_PREFIX))
        {
            let state = check(buf, &cli.subject);
            buf.fill(0);
            return Ok(json!({"jsonrpc":"2.0","id":id,"result":{"identity":state}}));
        }
    }
    serde_json::from_slice(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_identity_is_checked_and_redacted_before_any_cache() {
        let binding = Binding::fixture("workbuddy-oauth:fixture");
        for (source, expected) in [
            (
                json!({"userId":"test-member", "enterpriseId":null}),
                "verified",
            ),
            (
                json!({"userId":"other", "userNickname":"test-member"}),
                "mismatch",
            ),
            (
                json!({"userId":"test-member", "enterpriseId":"company"}),
                "mismatch",
            ),
            (json!({"userId":""}), "signed_out"),
            (Value::Null, "signed_out"),
        ] {
            let mut raw = serde_json::to_vec(&json!({"id":"wb_identity_5","jsonrpc":"2.0",
                "result":{"userInfo":source,"private":"not-for-cache"}}))
            .unwrap();
            let safe = frame(&mut raw, Some(&binding)).unwrap();
            assert_eq!(
                safe,
                json!({"id":"wb_identity_5","jsonrpc":"2.0","result":{"identity":expected}})
            );
            assert!(raw.iter().all(|b| *b == 0));
        }
        let mut failed =
            br#"{"id":"wb_identity_77","error":{"message":"private detail"}}"#.to_vec();
        let sanitized = frame(&mut failed, Some(&binding)).unwrap();
        assert_eq!(sanitized["result"]["identity"], "unverified");
        assert!(!sanitized.to_string().contains("private detail"));
        let mut rpc = br#"{"id":9,"method":"session/request_permission"}"#.to_vec();
        assert_eq!(frame(&mut rpc, Some(&binding)).unwrap()["id"], 9);
    }
}
