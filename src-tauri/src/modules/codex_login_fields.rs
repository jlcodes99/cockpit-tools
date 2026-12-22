//! Pure helpers for desktop sign-in. Only the three-column import's
//! plain Base32 format is supported. Never guess parameters for otpauth URIs.
use ring::hmac;
use std::num::NonZeroU32;
use url::Url;
use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Field {
    Email,
    Password,
    Code,
}

#[derive(Debug, PartialEq)]
pub(super) enum Problem {
    Inactive,
    Missing,
    Rollover,
    Clipboard,
}

/// Record only writes that the selected WebView acknowledged. A login hint
/// may skip the first step if the site visibly confirms the selected address.
pub(super) fn next_field(
    previous: Option<Field>,
    step: &str,
    displayed: Option<&str>,
    expected: &str,
) -> Result<Option<Field>, Problem> {
    if expected.is_empty() || displayed.is_some_and(|value| !value.eq_ignore_ascii_case(expected)) {
        return Err(Problem::Inactive);
    }
    match (previous, step) {
        (None, "email") => Ok(Some(Field::Email)),
        // A hinted sign-in can paint the password box before the read-only
        // identity. Keep polling without reading a password until it matches.
        (None, "password") => Ok(displayed.map(|_| Field::Password)),
        (Some(Field::Email), "password") => Ok(Some(Field::Password)),
        (Some(Field::Password), "totp") => Ok(Some(Field::Code)),
        (Some(Field::Email), "email") | (Some(Field::Password), "password") => Ok(None),
        _ => Err(Problem::Inactive),
    }
}

pub(super) fn fresh_code(generated: i64, now: i64) -> bool {
    generated >= 0 && now >= generated && generated / 30 == now / 30 && now % 30 < 27
}

/// Called while both the application's copy slot and the Windows clipboard
/// are locked. A late timer must never clear a replacement from any source.
pub(super) fn retire_copy(
    tracked: &mut Option<NonZeroU32>,
    expected: NonZeroU32,
    observed: Option<NonZeroU32>,
    clear: impl FnOnce() -> bool,
) -> bool {
    if *tracked != Some(expected) {
        return true;
    }
    let Some(sequence) = observed else {
        return false;
    };
    if sequence == expected && !clear() {
        return false;
    }
    *tracked = None;
    true
}

pub(super) fn eligible_page(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("auth.openai.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

/// A menu belongs to one editable target in one document. Even navigating
/// back to the same URL must invalidate a menu opened on an earlier document.
pub(super) fn same_editor(
    requested: &Url,
    current: &Url,
    top_level: bool,
    editable: bool,
    opened_at: u64,
    current_document: u64,
) -> bool {
    top_level
        && editable
        && opened_at == current_document
        && requested == current
        && eligible_page(current)
}

pub(super) fn copy_value(
    field: Field,
    email: &str,
    password: &str,
    secret: &str,
    now: i64,
) -> Result<(Zeroizing<String>, u64), Problem> {
    const LIFE: u64 = 20;
    let (value, lifetime) = match field {
        Field::Email => (email.to_owned(), LIFE),
        Field::Password => (password.to_owned(), LIFE),
        Field::Code => {
            let now = u64::try_from(now).map_err(|_| Problem::Inactive)?;
            let remaining = 30 - now % 30;
            if remaining < 4 {
                return Err(Problem::Rollover);
            }
            let encoded = Zeroizing::new(
                secret
                    .chars()
                    .filter(|c| !c.is_whitespace() && *c != '-')
                    .map(|c| c.to_ascii_uppercase())
                    .collect::<String>(),
            );
            let base = encoded.trim_end_matches('=');
            if base.len() < 16
                || (base.len() != encoded.len()
                    && (encoded.len() % 8 != 0 || encoded.len() - base.len() > 6))
            {
                return Err(Problem::Missing);
            }
            let bytes = Zeroizing::new(
                data_encoding::BASE32_NOPAD
                    .decode(base.as_bytes())
                    .map_err(|_| Problem::Missing)?,
            );
            // RFC 6238 defaults used by the existing MFA screen for a bare key.
            let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &bytes);
            let tag = hmac::sign(&key, &(now / 30).to_be_bytes());
            let digest = tag.as_ref();
            let offset = usize::from(digest[19] & 0xf);
            let block = digest[offset..offset + 4]
                .try_into()
                .map_err(|_| Problem::Missing)?;
            let number = (u32::from_be_bytes(block) & 0x7fff_ffff) % 1_000_000;
            (format!("{number:06}"), LIFE.min(remaining))
        }
    };
    if value.is_empty() || value.contains(['\0', '\r', '\n']) {
        return Err(Problem::Missing);
    }
    Ok((Zeroizing::new(value), lifetime))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_sign_in_moves_forward_once_with_matching_identity() {
        let email = "person+tag@example.invalid";
        let next = |previous, step, displayed| next_field(previous, step, displayed, email);
        assert_eq!(next(None, "email", None), Ok(Some(Field::Email)));
        assert_eq!(next(Some(Field::Email), "email", Some(email)), Ok(None));
        assert_eq!(
            next(Some(Field::Email), "password", None),
            Ok(Some(Field::Password))
        );
        assert_eq!(
            next(Some(Field::Password), "totp", None),
            Ok(Some(Field::Code))
        );
        assert_eq!(
            next(None, "password", Some("PERSON+tag@example.invalid")),
            Ok(Some(Field::Password))
        );
        assert_eq!(next(None, "password", None), Ok(None));
        assert_eq!(next(None, "password", Some(email)), Ok(Some(Field::Password)));
        for state in [
            None,
            Some(Field::Email),
            Some(Field::Password),
            Some(Field::Code),
        ] {
            for step in ["email", "password", "totp"] {
                assert_eq!(
                    next(state, step, Some("other@example.invalid")),
                    Err(Problem::Inactive)
                );
            }
        }
        for (state, step) in [
            (None, "totp"),
            (Some(Field::Email), "totp"),
            (Some(Field::Password), "email"),
            (Some(Field::Code), "totp"),
            (None, "unknown"),
        ] {
            assert_eq!(next(state, step, Some(email)), Err(Problem::Inactive));
        }
    }

    #[test]
    fn a_delayed_code_cannot_cross_its_period_or_the_expiry_margin() {
        assert!(fresh_code(30, 56));
        assert!(!fresh_code(30, 57));
        assert!(!fresh_code(56, 60));
        assert!(!fresh_code(60, 30));
        assert!(!fresh_code(-1, 0));
    }

    #[test]
    fn a_timer_only_clears_its_own_unchanged_copy_and_retries_busy_clipboards() {
        let first = NonZeroU32::new(1).unwrap();
        let second = NonZeroU32::new(2).unwrap();
        let mut tracked = Some(second);
        let never = || panic!("must not clear unrelated content");
        assert!(retire_copy(&mut tracked, first, Some(second), never));
        assert_eq!(tracked, Some(second));
        assert!(!retire_copy(&mut tracked, second, None, never));
        assert!(!retire_copy(&mut tracked, second, Some(second), || false));
        assert_eq!(tracked, Some(second));
        assert!(retire_copy(&mut tracked, second, Some(second), || true));
        assert_eq!(tracked, None);
        assert!(retire_copy(&mut tracked, second, Some(second), never));
        tracked = Some(first);
        assert!(retire_copy(&mut tracked, first, Some(second), never));
        assert_eq!(tracked, None);
    }

    #[test]
    fn only_the_official_https_login_origin_is_eligible() {
        assert!(eligible_page(
            &Url::parse("https://auth.openai.com/log-in").unwrap()
        ));
        for url in [
            "https://example.invalid/",
            "https://auth.openai.com.example.invalid/",
            "https://auth.openai.com:8443/",
            "https://name@auth.openai.com/",
            "http://auth.openai.com/",
            "http://localhost:1455/auth/callback",
            "about:blank",
        ] {
            assert!(!eligible_page(&Url::parse(url).unwrap()));
        }
    }

    #[test]
    fn editor_menu_rejects_frames_read_only_targets_and_stale_documents() {
        let page = Url::parse("https://auth.openai.com/log-in").unwrap();
        let next = page.join("/another").unwrap();
        let other = Url::parse("https://example.invalid/").unwrap();
        assert!(same_editor(&page, &page, true, true, 3, 3));
        assert!(!same_editor(&page, &page, true, false, 3, 3));
        assert!(!same_editor(&page, &page, false, true, 3, 3));
        assert!(!same_editor(&page, &page, true, true, 3, 4));
        assert!(!same_editor(&page, &next, true, true, 3, 3));
        assert!(!same_editor(&other, &other, true, true, 3, 3));
    }

    #[test]
    fn copy_returns_only_the_explicitly_requested_value() {
        let fields = |which| {
            copy_value(
                which,
                "user+alias@example.invalid",
                r"fixture\*中文",
                "",
                60,
            )
        };
        assert_eq!(
            fields(Field::Email).unwrap().0.as_str(),
            "user+alias@example.invalid"
        );
        assert_eq!(
            fields(Field::Password).unwrap().0.as_str(),
            r"fixture\*中文"
        );
        assert_eq!(fields(Field::Code).unwrap_err(), Problem::Missing);
        for value in ["", "one\ntwo", "a\0b"] {
            assert_eq!(
                copy_value(Field::Password, "", value, "", 60).unwrap_err(),
                Problem::Missing
            );
        }
    }

    #[test]
    fn code_matches_public_vectors_and_wont_expire_during_copy() {
        // Public RFC 6238 SHA-1 test key. Six-digit counterparts of its vectors.
        let public = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let code = |at| copy_value(Field::Code, "", "", public, at);
        assert_eq!(code(30).unwrap().0.as_str(), "287082");
        assert_eq!(code(56).unwrap().1, 4);
        assert_eq!(code(59).unwrap_err(), Problem::Rollover);
        assert_eq!(code(60).unwrap().0.as_str(), "359152");
        assert_eq!(code(60).unwrap().1, 20);
        assert_eq!(code(-1).unwrap_err(), Problem::Inactive);
        for invalid in [
            "012345",
            "otpauth://totp/test?secret=abc",
            "BAD!BASE32",
            "GEZDGNBVGY3TQOJQ=",
        ] {
            assert_eq!(
                copy_value(Field::Code, "", "", invalid, 90).unwrap_err(),
                Problem::Missing
            );
        }
    }
}
