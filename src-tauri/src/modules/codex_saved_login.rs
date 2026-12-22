//! An explicit choice made in the desktop OAuth dialog. It applies to one
//! login only, independently of browser and proxy preferences.
use serde::Deserialize;

const INVALID: &str = "CODEX_PRIVATE_BROWSER_SESSION_INVALID";
pub(crate) const CHANGED: &str = "CODEX_OAUTH_RESTART_REQUIRED: CODEX_SAVED_LOGIN_CHANGED";

#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedLogin {
    pub id: String,
    pub email: String,
}

impl std::fmt::Debug for SavedLogin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SavedLogin(..)")
    }
}

impl SavedLogin {
    pub(super) fn check_index<'a>(
        &self,
        entries: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Result<(), String> {
        let Some((local, domain)) = self.email.split_once('@') else {
            return Err(INVALID.into());
        };
        if local.is_empty()
            || domain.contains('@')
            || !domain.contains('.')
            || domain.split('.').any(str::is_empty)
            || self.id.is_empty()
            || self.id.trim() != self.id
            || self.id.contains(['/', '\\', ':'])
            || self.id.chars().any(char::is_control)
            || self.email.contains("----")
            || self.email.starts_with(['{', '['])
            || self
                .email
                .chars()
                .any(|c| c.is_control() || c.is_whitespace())
        {
            return Err(INVALID.into());
        }
        let mut found = entries.filter(|(id, _)| *id == self.id);
        if !found
            .next()
            .is_some_and(|(_, email)| email.trim().eq_ignore_ascii_case(&self.email))
            || found.next().is_some()
        {
            return Err(INVALID.into());
        }
        Ok(())
    }

    pub(super) fn check_target(&self, target_id: Option<&str>) -> Result<(), String> {
        if target_id != Some(self.id.as_str()) {
            return Err(CHANGED.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_alone_never_selects_an_account() {
        let choice = SavedLogin {
            id: "first".into(),
            email: "user+tag@example.invalid".into(),
        };
        let entries = [
            ("first", "User+tag@example.invalid"),
            ("second", "user+tag@example.invalid"),
        ];
        assert!(choice.check_index(entries.into_iter()).is_ok());
        assert!(choice.check_index(entries[1..].iter().copied()).is_err());
        assert!(choice
            .check_index([("first", "different@example.invalid")].into_iter())
            .is_err());
        assert!(choice
            .check_index([entries[0], entries[0]].into_iter())
            .is_err());
        assert!(choice.check_target(None).is_err());
        assert!(choice.check_target(Some("second")).is_err());
        assert!(choice.check_target(Some("first")).is_ok());
        assert!(!format!("{choice:?}").contains("user"));
    }

    #[test]
    fn choices_cannot_carry_form_details_or_paths() {
        let value = r#"{"id":"abc","email":"test@example.invalid","password":"fixture"}"#;
        assert!(serde_json::from_str::<SavedLogin>(value).is_err());
        for (id, email) in [
            ("../test", "user@example.invalid"),
            ("test\taccount", "user@example.invalid"),
            (" test", "user@example.invalid"),
            ("item", "user@bad..invalid"),
            ("item", "user@.invalid"),
            ("item", "user@host"),
            ("item", "{user@example.invalid"),
            ("item", "user@example.invalid----fixture"),
            ("item", "@example.invalid"),
            ("item", "user@"),
            ("item", "user@x@example.invalid"),
            ("item", "user\n@example.invalid"),
        ] {
            let choice = SavedLogin {
                id: id.into(),
                email: email.into(),
            };
            assert!(choice.check_index([(id, email)].into_iter()).is_err());
        }
    }
}
