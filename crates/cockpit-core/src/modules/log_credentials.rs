//! Filter credential values only in the local log copy, never the request.
use regex::Regex;
use std::{borrow::Cow, sync::LazyLock};

pub(super) fn redact(message: &str) -> Cow<'_, str> {
    static FIELD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r#"(?ix)(?P<label>"#,
            r#"(?:\b(?:access[-_]?token|refresh[-_]?token|id[-_]?token|auth1(?:[-_]?token)?|api[-_]?key|token|password|passwd|(?:client[-_]?)?secret|code[-_]?verifier|authorization|authorization[-_]?code)["']?\s*[:=]\s*|[?&\#](?:state|code|key)=)"#,
            r#"(?:(?:bearer|basic)\s+)?|\b(?:bearer|basic)\s+)"#,
            // Quoted credentials may contain spaces, punctuation or escaped quotes.
            r#"(?:(?P<dq>")(?:[^"\\\r\n]|\\.)*(?:"|$)|(?P<sq>')(?:[^'\\\r\n]|\\.)*(?:'|$)|[^\s"'\[\]\{\},;&<>]+)"#
        )).expect("valid credential pattern")
    });
    FIELD.replace_all(message, "${label}${dq}${sq}[REDACTED]${sq}${dq}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_diagnostics_keep_status_and_timing_without_login_values() {
        let message = concat!(
            "401 Authorization: Bearer fixture-access, X-Api-Key: fixture-key ",
            "https://example.invalid/?state=login-state&code=login-code&retry=1 ",
            r#"{"refreshToken":"fixture-refresh","id_token":"fixture-id","secret":"not-auth"} "#,
            "Basic fixture-basic; elapsed=40ms"
        );
        let safe = redact(message);
        assert!(
            !safe.contains("fixture-") && !safe.contains("login-"),
            "{safe}"
        );
        assert!(safe.contains("401") && safe.contains("elapsed=40ms") && safe.contains("retry=1"));
        let summary =
            r#"{"access_token":{"length":291,"present":true},"state":"running","tokens":45}"#;
        assert_eq!(redact(summary), summary);
    }

    #[test]
    fn quoted_credentials_include_spaces_escapes_and_punctuation() {
        let safe =
            redact(r#"{"password":"first part, \"last part\"","secret":"hidden","status":403}"#);
        let value: serde_json::Value = serde_json::from_str(&safe).unwrap();
        assert_eq!(value["password"], "[REDACTED]");
        assert_eq!(value["secret"], "[REDACTED]");
        assert_eq!(value["status"], 403);
        assert_eq!(
            redact("passwd='first and last' elapsed=5"),
            "passwd='[REDACTED]' elapsed=5"
        );
        assert_eq!(
            redact(r#"{"Authorization":"Bearer with spaces"}"#),
            r#"{"Authorization":"[REDACTED]"}"#
        );
    }

    #[test]
    fn auth1_tokens_are_redacted() {
        let safe = redact("attempt 1/3, auth1=auth1_secret_value_123 x-devin-auth1-token: auth1_hdr_456 auth1_token=auth1_kv_789");
        assert!(!safe.contains("auth1_secret_value_123"), "{safe}");
        assert!(!safe.contains("auth1_hdr_456"), "{safe}");
        assert!(!safe.contains("auth1_kv_789"), "{safe}");
        assert!(safe.contains("[REDACTED]"), "{safe}");
    }
}
