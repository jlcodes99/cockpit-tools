use crate::models::codex::CodexAccount;
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{LazyLock, Mutex},
};

/// Serializes only async harness fixtures. Production unit tests use their own TempDirs.
pub static FIXTURE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
pub static STATE: LazyLock<Mutex<MockState>> = LazyLock::new(|| Mutex::new(MockState::default()));

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsumeCall {
    pub account_id: String,
    pub request_id: String,
    pub identity: String,
    pub credit_id: Option<String>,
    pub body: serde_json::Value,
    /// Verified at mock transport entry, before any synthetic server outcome.
    pub persisted_pending: Option<serde_json::Value>,
}
#[derive(Default)]
pub struct MockState {
    pub data_dir: Option<PathBuf>,
    pub accounts: HashMap<String, CodexAccount>,
    pub snapshot: Option<Result<codex_quota::CodexResetCreditsSnapshot, String>>,
    pub fetch_calls: Vec<(String, String)>,
    pub consume_calls: Vec<ConsumeCall>,
    pub(crate) outcomes: VecDeque<
        Result<codex_quota::ResetCreditConsumeResponse, codex_quota::reset_credit_policy::ResetCreditConsumeError>,
    >,
    pub after_fetch_account: Option<CodexAccount>,
    pub fetch_entered: Option<std::sync::Arc<tokio::sync::Notify>>,
    pub fetch_release: Option<std::sync::Arc<tokio::sync::Notify>>,
    pub consume_entered: Option<std::sync::Arc<tokio::sync::Notify>>,
    pub consume_release: Option<std::sync::Arc<tokio::sync::Notify>>,
}

pub mod config {
    pub struct UserConfig {
        pub language: String,
    }
    pub fn get_user_config() -> UserConfig {
        UserConfig {
            language: "en".into(),
        }
    }
    pub fn get_data_dir() -> Result<std::path::PathBuf, String> {
        super::STATE
            .lock()
            .unwrap()
            .data_dir
            .clone()
            .ok_or_else(|| "Harness refuses access without an explicit TempDir".into())
    }
}
pub mod logger {
    pub fn log_warn(_: &str) {}
    pub fn log_info(_: &str) {}
}
pub mod i18n {
    pub fn translate(_: &str, key: &str, _: &[(&str, &str)]) -> String {
        key.into()
    }
}
pub mod background_maintenance {
    pub const BATCH_ROWS: usize = 32;
    pub const BATCH_BYTES: u64 = 2 * 1024 * 1024;
    pub const BATCH_TIME: std::time::Duration = std::time::Duration::from_millis(25);
    // No thread, no implicit migration, no late writes after a fixture has been dropped.
    pub fn schedule(_: String, _: impl FnMut() -> Result<bool, String> + Send + 'static) {}
}
pub mod codex_account {
    pub fn load_account(id: &str) -> Option<crate::models::codex::CodexAccount> {
        super::STATE.lock().unwrap().accounts.get(id).cloned()
    }
    pub async fn prepare_account_for_injection(
        id: &str,
    ) -> Result<crate::models::codex::CodexAccount, String> {
        load_account(id).ok_or_else(|| "missing synthetic account".into())
    }
    pub fn save_account_preserving_egress_proxy(
        _: &crate::models::codex::CodexAccount,
    ) -> Result<(), String> {
        Ok(())
    }
    pub fn begin_reset_credit_details(
        _: &crate::models::codex::CodexAccount,
    ) -> Option<std::time::Instant> {
        None
    }
    pub fn remember_reset_credit_details(
        _: &crate::models::codex::CodexAccount,
        _: &super::codex_quota::CodexResetCreditsSnapshot,
        _: std::time::Instant,
    ) {
    }
}
pub mod codex_oauth {
    pub fn is_token_expired(token: &str) -> bool {
        token == "expired"
    }
}

#[path = "../../../src-tauri/src/modules/codex_reset_automation.rs"]
pub mod codex_reset_automation;
#[path = "../../../crates/cockpit-core/src/modules/legacy_json_input.rs"]
pub(crate) mod legacy_json_input;

#[path = "quota.rs"]
pub mod codex_quota;

#[cfg(test)]
#[path = "orchestration_tests.rs"]
mod orchestration_tests;
#[cfg(test)]
#[path = "transport.rs"]
mod transport;
