use super::antigravity_account_index_store::{IndexDocument, IndexStore, State, StoredSummary};
use crate::models::codex::{CodexAccountIndex, CodexAccountSummary};

pub(crate) type CodexIndexStore = IndexStore<CodexAccountIndex>;

impl IndexDocument for CodexAccountIndex {
    const LEGACY_FILE: &'static str = "codex_accounts.json";
    const DATABASE: &'static str = "codex_accounts.sqlite";
    const KEY: &'static str = "codex-account-index";
    const MIN_DETAIL_SCHEMA: u32 = 2;
    const CHECK_REVISION: bool = true;

    fn from_storage(state: State, rows: Vec<StoredSummary>) -> Result<Self, String> {
        Ok(Self {
            version: state.version.ok_or("Codex 账号索引缺少版本")?,
            detail_schema_version: state.detail_schema.unwrap_or_default(),
            current_account_id: state.current_id,
            storage_revision: state.revision,
            accounts: rows
                .into_iter()
                .map(|row| CodexAccountSummary {
                    id: row.id,
                    email: row.email,
                    plan_type: row.plan_type,
                    subscription_active_until: row.subscription_active_until,
                    created_at: row.created_at,
                    last_used: row.last_used,
                })
                .collect(),
        })
    }

    fn storage_state(&self) -> State {
        State::for_document(
            self.version.clone(),
            self.current_account_id.clone(),
            self.detail_schema_version,
            self.storage_revision,
        )
    }

    fn storage_rows(&self) -> impl Iterator<Item = Result<StoredSummary, String>> {
        self.accounts.iter().map(|row| {
            Ok(StoredSummary {
                id: row.id.clone(),
                email: row.email.clone(),
                name: None,
                plan_type: row.plan_type.clone(),
                subscription_active_until: row.subscription_active_until.clone(),
                created_at: row.created_at,
                last_used: row.last_used,
                ..StoredSummary::default()
            })
        })
    }

    fn mark_legacy(&mut self) {
        self.storage_revision = Some(0);
    }
}
