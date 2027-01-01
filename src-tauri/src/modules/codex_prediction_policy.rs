//! Composer prediction preferences for the shared Codex API service.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Choice {
    #[default]
    Inherit,
    Allow,
    Deny,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct Policy {
    subscription: Choice,
    api: Choice,
    accounts: HashMap<String, Choice>,
    providers: HashMap<String, Choice>,
}

#[derive(Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub(crate) enum Target {
    Subscription,
    Api,
    Account { id: String },
    Provider { id: String },
}

impl Policy {
    pub(crate) fn set(&mut self, target: Target, choice: Choice) -> Result<(), String> {
        let (overrides, id) = match target {
            Target::Subscription => {
                self.subscription = choice;
                return Ok(());
            }
            Target::Api => {
                self.api = choice;
                return Ok(());
            }
            Target::Account { id } => (&mut self.accounts, id),
            Target::Provider { id } => (&mut self.providers, id),
        };
        if id.trim().is_empty() {
            return Err("CODEX_PREDICTION_TARGET_REQUIRED".into());
        }
        if choice == Choice::Inherit {
            overrides.remove(&id);
        } else {
            overrides.insert(id, choice);
        }
        Ok(())
    }

    pub(crate) fn has_overrides(&self) -> bool {
        !self.accounts.is_empty()
            || !self.providers.is_empty()
            || self.subscription == Choice::Deny
            || self.api == Choice::Deny
    }

    pub(crate) fn needs_account(&self, id: &str, known_api: Option<bool>) -> bool {
        if self.accounts.get(id).is_some_and(|choice| *choice != Choice::Inherit) {
            return false;
        }
        (known_api != Some(false) && !self.providers.is_empty())
            || (known_api.is_none() && (self.subscription == Choice::Deny || self.api == Choice::Deny))
    }

    pub(crate) fn allows(&self, id: &str, api: Option<bool>, provider: Option<&str>) -> bool {
        let account = self.accounts.get(id).copied().unwrap_or_default();
        let provider = provider
            .and_then(|key| self.providers.get(key))
            .copied()
            .unwrap_or_default();
        let channel = match api {
            Some(true) => self.api,
            Some(false) => self.subscription,
            None => Choice::Inherit,
        };
        [account, provider, channel]
            .into_iter()
            .find(|v| *v != Choice::Inherit)
            != Some(Choice::Deny)
    }

    pub(crate) fn forget(&mut self, id: &str) {
        self.accounts.remove(id);
    }
}

#[derive(Serialize)]
pub(crate) struct Settings {
    pub enabled: bool,
    pub policy: Policy,
}

impl From<&super::UserConfig> for Settings {
    fn from(config: &super::UserConfig) -> Self {
        Self {
            enabled: config.codex_app_native_predictions_enabled,
            policy: config.codex_pool_predictions.clone(),
        }
    }
}

pub(crate) fn current() -> Result<Settings, String> {
    let config = super::get_runtime_state()
        .read()
        .map_err(|_| "CODEX_PREDICTION_SETTINGS_UNAVAILABLE")?;
    Ok(Settings::from(&config.user_config))
}

pub(crate) fn forget_deleted_account(id: &str) -> Result<(), String> {
    if current()?.policy.accounts.contains_key(id) {
        super::patch_user_config(|config| {
            config.codex_pool_predictions.forget(id);
            Ok(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherited_defaults_and_explicit_exceptions_round_trip_independently() {
        let mut policy: Policy = serde_json::from_str("{}").unwrap();
        assert!(!policy.has_overrides());
        policy.set(Target::Api, Choice::Deny).unwrap();
        assert!(!policy.needs_account("a", Some(true)));
        assert!(policy.needs_account("a", None));
        assert!(policy.allows("a", Some(false), None));
        assert!(!policy.allows("b", Some(true), None));
        policy
            .set(Target::Provider { id: "p".into() }, Choice::Allow)
            .unwrap();
        policy
            .set(Target::Account { id: "c".into() }, Choice::Deny)
            .unwrap();
        let mut policy: Policy =
            serde_json::from_value(serde_json::to_value(policy).unwrap()).unwrap();
        assert!(policy.allows("b", Some(true), Some("p")));
        assert!(policy.needs_account("b", Some(true)));
        assert!(!policy.needs_account("b", Some(false)));
        assert!(!policy.needs_account("c", None));
        assert!(!policy.allows("c", Some(true), Some("p")));
        policy
            .set(Target::Account { id: "c".into() }, Choice::Inherit)
            .unwrap();
        assert!(policy.allows("c", Some(true), Some("p")));
        assert!(!policy.allows("c", Some(true), Some("other")));
    }
}
