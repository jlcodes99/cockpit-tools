fn mask_id_for_log(value: &str) -> String {
    let normalized = normalize_non_empty(Some(value)).unwrap_or_default();
    let chars: Vec<char> = normalized.chars().collect();
    if chars.len() <= 12 {
        return normalized;
    }
    let prefix: String = chars.iter().take(6).collect();
    let suffix: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{}***{}", prefix, suffix)
}

fn is_allowed_trae_host(host: &str) -> bool {
    let normalized = host.trim().trim_end_matches('.').to_ascii_lowercase();
    const ALLOWED_SUFFIXES: [&str; 6] = [
        "trae.ai",
        "trae.cn",
        "trae.com.cn",
        "traeapi.us",
        "marscode.com",
        "marscode.cn",
    ];
    ALLOWED_SUFFIXES
        .iter()
        .any(|allowed| normalized == *allowed || normalized.ends_with(&format!(".{}", allowed)))
}

fn callback_validation_error() -> String {
    crate::modules::i18n::translate(
        &crate::modules::config::get_user_config().language,
        "common.oauthCallbackInvalid",
        &[],
    )
}

fn trusted_login_url(raw: &str) -> Option<Url> {
    let raw = raw.trim();
    let parsed = if raw.contains("://") {
        Url::parse(raw).ok()?
    } else {
        Url::parse(&format!("https://{}", raw.trim_start_matches('/'))).ok()?
    };
    (parsed.scheme() == "https"
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && is_allowed_trae_host(parsed.host_str()?))
    .then_some(parsed)
}

fn checked_callback_origin(host: &str, trace: Option<&str>, expected: &str) -> Option<String> {
    if trace.is_some_and(|value| value != expected) {
        return None;
    }
    Some(trusted_login_url(host)?.origin().ascii_serialization())
}

fn accept_callback(login_id: &str, mut payload: TraeCallbackPayload) -> Result<(), String> {
    let accepted = {
        let mut guard = PENDING_OAUTH_STATE
            .lock()
            .map_err(|_| callback_validation_error())?;
        let state = guard.get_mut(login_id).filter(|state| {
            !state.cancelled
                && state.expires_at >= now_timestamp()
                && state.callback_result.is_none()
        });
        state.is_some_and(|state| {
            let Some(origin) = checked_callback_origin(
                &payload.login_host,
                payload.login_trace_id.as_deref(),
                &state.login_trace_id,
            ) else {
                return false;
            };
            payload.login_host = origin;
            state.callback_result = Some(Ok(payload));
            persist_pending_login(state);
            true
        })
    };
    accepted.then_some(()).ok_or_else(callback_validation_error)
}

#[cfg(test)]
mod trae_oauth_validation_tests {
    use super::{is_allowed_trae_host, mask_id_for_log, trusted_login_url};

    #[test]
    fn callback_is_validated_before_success_with_or_without_trace() {
        use super::checked_callback_origin;
        let host = "https://www.trae.cn/callback";
        assert_eq!(
            checked_callback_origin(host, Some("expected"), "expected").as_deref(),
            Some("https://www.trae.cn")
        );
        assert!(checked_callback_origin(host, None, "expected").is_some());
        assert!(checked_callback_origin(host, Some("previous"), "expected").is_none());
        assert!(checked_callback_origin("https://other.invalid", None, "expected").is_none());
        assert!(checked_callback_origin("www.trae.ai", Some("a"), "a").is_some());
    }

    #[test]
    fn enforces_trusted_https_trae_hosts_and_masks_unicode_safely() {
        assert!(is_allowed_trae_host("www.trae.ai"));
        assert!(is_allowed_trae_host("api.marscode.cn"));
        assert!(!is_allowed_trae_host("trae.ai.example.invalid"));
        assert!(trusted_login_url("http://www.trae.ai").is_none());
        assert!(trusted_login_url("https://user:pass@www.trae.ai").is_none());
        assert!(trusted_login_url("https://www.trae.ai/callback").is_some());

        let masked = mask_id_for_log("用户标识一二三四五六七八九十");
        assert!(masked.contains("***"));
    }
}
