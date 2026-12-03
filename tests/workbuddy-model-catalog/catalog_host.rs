//! In-memory storage boundary for the extracted real provider commit functions.
use crate::models::{codex::CodexAccount, workbuddy::WorkbuddyAccount};
use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex},
};

pub(crate) static FIXTURE_LOCK: Mutex<()> = Mutex::new(());
pub(crate) static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| Mutex::new(Store::default()));

#[derive(Default)]
pub(crate) struct Store {
    pub accounts: BTreeMap<String, CodexAccount>,
    pub sources: BTreeMap<String, WorkbuddyAccount>,
    pub writes: usize,
    pub reject_save: bool,
}

pub mod workbuddy_account {
    pub fn load_account(id: &str) -> Option<crate::models::workbuddy::WorkbuddyAccount> {
        super::STORE.lock().unwrap().sources.get(id).cloned()
    }
}

pub mod codex_account {
    use crate::models::codex::CodexAccount;
    use std::sync::Mutex;

    static CODEX_ACCOUNT_MUTATION_LOCK: Mutex<()> = Mutex::new(());

    pub fn load_account(id: &str) -> Option<CodexAccount> {
        super::STORE.lock().unwrap().accounts.get(id).cloned()
    }
    pub fn list_accounts() -> Vec<CodexAccount> {
        super::STORE
            .lock()
            .unwrap()
            .accounts
            .values()
            .cloned()
            .collect()
    }
    fn load_account_with_summary(id: &str, _: Option<()>) -> Result<Option<CodexAccount>, String> {
        Ok(load_account(id))
    }
    fn save_account_with_tombstone_guard(account: &CodexAccount) -> Result<(), String> {
        let mut state = super::STORE.lock().unwrap();
        if state.reject_save || !state.accounts.contains_key(&account.id) {
            return Err("SYNTHETIC_SAVE_REJECTED".into());
        }
        state.accounts.insert(account.id.clone(), account.clone());
        state.writes += 1;
        Ok(())
    }

    include!(concat!(env!("OUT_DIR"), "/provider_catalog.rs"));

    #[cfg(test)]
    mod tests {
        use super::*;
        include!("catalog_tests.rs");
    }
}

pub(crate) fn fixture() -> (CodexAccount, WorkbuddyAccount) {
    let source = serde_json::from_value(serde_json::json!({
        "id":"synthetic-source", "email":"synthetic@example.invalid", "uid":"synthetic-user",
        "access_token":"synthetic-access-token", "enterprise_id":"team-one", "domain":"synthetic-domain",
        "created_at":0, "last_used":0
    })).unwrap();
    let account = CodexAccount {
        id: "synthetic-link".into(),
        api_key_auth: true,
        api_credential_kind: Some("workbuddy_acp".into()),
        api_credential_ref: Some("synthetic-source".into()),
        api_base_url: Some("workbuddy-acp://native".into()),
        api_model_catalog: vec!["workbuddy-default".into()],
        api_model_mappings: vec!["synthetic-user-mapping".into()],
        workbuddy_model_catalog_scope: None,
        token_generation: 5,
        account_name: Some("Synthetic name".into()),
        egress_proxy_url: Some("http://synthetic.invalid:1".into()),
        api_startup_model: Some("workbuddy-default".into()),
        quota_marker: 19,
    };
    (account, source)
}

pub(crate) fn install_fixture() -> (CodexAccount, WorkbuddyAccount) {
    let (account, source) = fixture();
    let mut store = STORE.lock().unwrap();
    *store = Store::default();
    store.accounts.insert(account.id.clone(), account.clone());
    store.sources.insert(source.id.clone(), source.clone());
    (account, source)
}
