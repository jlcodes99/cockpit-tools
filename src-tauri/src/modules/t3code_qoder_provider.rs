use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

use crate::models::qoder::QoderAccount;
use crate::models::t3code::normalize_quota_timestamp;
use crate::models::t3code::{
    T3CodeBindableAccountView, T3CodeQuotaRemaining, T3CodeQuotaWindowView,
};
use crate::modules::{
    qoder_account,
    qoder_channel::{self, CredentialSource},
    qoder_cn_account::QoderCnAccountStore,
    qoder_cn_clients,
    qoder_native::{self, NativeRegion},
    qoder_oauth, qoder_usage,
};

use super::{
    cockpit_provider_dir, credit_window, env_item, reported_plan, PLATFORM_QODER, PLATFORM_QODER_CN,
};

#[derive(Clone, Copy)]
pub(in crate::modules::t3code_provider_bindings) struct QoderProvider {
    domestic: bool,
}

impl QoderProvider {
    pub(in crate::modules::t3code_provider_bindings) fn from_platform(
        platform: &str,
    ) -> Option<Self> {
        match platform {
            PLATFORM_QODER => Some(Self { domestic: false }),
            PLATFORM_QODER_CN => Some(Self { domestic: true }),
            _ => None,
        }
    }

    fn platform(self) -> &'static str {
        if self.domestic {
            PLATFORM_QODER_CN
        } else {
            PLATFORM_QODER
        }
    }

    fn source(self) -> CredentialSource {
        if self.domestic {
            CredentialSource::PublicCn
        } else {
            CredentialSource::GlobalIde
        }
    }

    fn config_env(self) -> &'static str {
        if self.domestic {
            "QODERCN_CONFIG_DIR"
        } else {
            "QODER_CONFIG_DIR"
        }
    }

    fn token_env(self) -> &'static str {
        if self.domestic {
            "QODERCN_PERSONAL_ACCESS_TOKEN"
        } else {
            "QODER_PERSONAL_ACCESS_TOKEN"
        }
    }

    fn profile_dir(self, state_dir: &Path, instance_id: &str, account_id: &str) -> PathBuf {
        cockpit_provider_dir(state_dir, self.platform(), instance_id)
            .join("profiles")
            .join(format!("{:x}", Sha256::digest(account_id.as_bytes())))
    }

    pub(in crate::modules::t3code_provider_bindings) fn auth_paths(
        self,
        state_dir: &Path,
        instance_id: &str,
        account_id: &str,
    ) -> [PathBuf; 2] {
        let auth_dir = self
            .profile_dir(state_dir, instance_id, account_id)
            .join(".auth");
        [auth_dir.join("user"), auth_dir.join("machine_id")]
    }

    pub(in crate::modules::t3code_provider_bindings) fn matches_binding(
        self,
        state_dir: &Path,
        instance_id: &str,
        account_id: &str,
        entry: Option<&Map<String, Value>>,
    ) -> bool {
        let expected = self.profile_dir(state_dir, instance_id, account_id);
        let environment = entry
            .and_then(|obj| obj.get("environment"))
            .and_then(Value::as_array);
        let configured = environment
            .and_then(|items| {
                items
                    .iter()
                    .rev()
                    .find(|item| item["name"].as_str() == Some(self.config_env()))
            })
            .and_then(|item| item["value"].as_str());
        configured.is_some_and(|path| Path::new(path) == expected)
            && self
                .auth_paths(state_dir, instance_id, account_id)
                .iter()
                .all(|path| path.is_file())
    }

    pub(super) fn list_accounts(self) -> Vec<T3CodeBindableAccountView> {
        let accounts = if self.domestic {
            QoderCnAccountStore::default_store()
                .and_then(|store| store.list_accounts())
                .unwrap_or_default()
        } else {
            qoder_account::list_accounts()
        };
        accounts
            .into_iter()
            .filter_map(|account| self.account_view(account))
            .collect()
    }

    pub(super) fn load_account(self, id: &str) -> Option<T3CodeBindableAccountView> {
        let account = if self.domestic {
            QoderCnAccountStore::default_store().ok()?.load_account(id).ok().flatten()
        } else {
            qoder_account::load_account(id)
        }?;
        self.account_view(account)
    }

    fn account_view(self, account: QoderAccount) -> Option<T3CodeBindableAccountView> {
        if qoder_channel::credential_source(&account).ok()? != self.source() {
            return None;
        }
        qoder_oauth::access_token_from_info(account.auth_user_info_raw.as_ref())?;
        let windows = quota_window(&account).into_iter().collect();
        Some(T3CodeBindableAccountView {
            id: account.id,
            driver: self.platform().to_string(),
            email: account.email,
            display_name: account.display_name.filter(|name| !name.trim().is_empty()),
            plan_badge: reported_plan(account.plan_type.as_deref())
                .unwrap_or("UNKNOWN")
                .to_string(),
            region: None,
            plan_badge_kind: None,
            auth_mode: "oauth".to_string(),
            auth_expired: false,
            is_api_service: false,
            workspace_id: None,
            quota_updated_at: normalize_quota_timestamp(account.usage_updated_at),
            windows,
            quota_summary_groups: None,
            provider_quota: None,
            primary_percent: None,
            secondary_percent: None,
            speed_tok_per_sec: None,
            cache_hit_percent: None,
        })
    }

    pub(in crate::modules::t3code_provider_bindings) async fn prepare(
        self,
        account_id: &str,
    ) -> Result<(), String> {
        qoder_oauth::prepare_account_for_client(account_id, self.source()).await
    }

    pub(super) async fn refresh_quota(self, account_id: &str) -> Result<(), String> {
        let account =
            qoder_oauth::refresh_account_for_source(account_id, Some(self.source())).await?;
        match account.quota_query_last_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    pub(super) fn write_binding(
        self,
        state_dir: &Path,
        instance_id: &str,
        account_id: &str,
        config: &mut Map<String, Value>,
        environment: &mut Vec<Value>,
    ) -> Result<String, String> {
        let executable = qoder_cn_clients::resolve_t3_cli(self.domestic)?;
        let profile_dir = self.profile_dir(state_dir, instance_id, account_id);
        let region = if self.domestic {
            NativeRegion::Cn
        } else {
            NativeRegion::Global
        };
        let email = qoder_native::write_t3_cli_profile(region, account_id, &profile_dir)?;
        config.insert("source".into(), json!("local"));
        config.insert("commandPath".into(), json!(executable));
        config.insert("commandArgs".into(), json!(["--acp"]));
        environment.push(env_item(self.config_env(), &profile_dir.to_string_lossy()));
        // The CLI prefers a PAT from the environment over its saved login.
        environment.push(env_item(self.token_env(), ""));
        Ok(email)
    }
}

fn quota_window(account: &QoderAccount) -> Option<T3CodeQuotaWindowView> {
    let (used, total, remaining, percent) = account
        .auth_credit_usage_raw
        .as_ref()
        .and_then(qoder_usage::scoped_credits)
        .unwrap_or((
            account.credits_used,
            account.credits_total,
            account.credits_remaining,
            account.credits_usage_percent,
        ));
    let nonnegative = |value: &f64| value.is_finite() && *value >= 0.0;
    if let Some(amount) = remaining
        .filter(nonnegative)
        .or_else(|| Some((total.filter(nonnegative)? - used.filter(nonnegative)?).max(0.0)))
    {
        return Some(credit_window(amount));
    }
    let used_percent = percent.filter(nonnegative)?;
    Some(T3CodeQuotaWindowView {
        id: "credits".to_string(),
        label: "Credits".to_string(),
        remaining: T3CodeQuotaRemaining::Percent {
            remaining_percent: (100.0 - used_percent).clamp(0.0, 100.0).round() as i32,
        },
        reset_time: None,
    })
}
