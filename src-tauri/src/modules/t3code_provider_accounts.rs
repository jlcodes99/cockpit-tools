//! Resolve provider accounts for the app overlay without opening the selector library.
use super::*;
use crate::modules::antigravity_account_index_store::{
    ensure_normalized_email_index, AccountSummaryMatch, IndexDocument, IndexStore, StoredSummary,
};

fn schedule_email_index(path: PathBuf) {
    crate::modules::background_maintenance::schedule(
        format!("account-email-index:{}", path.display()),
        move || ensure_normalized_email_index(&path),
    );
}

#[derive(Default)]
pub(super) struct FocusedAccounts {
    accounts: HashMap<(String, String), Option<T3CodeBindableAccountView>>,
    email_ids: HashMap<(String, String), Vec<String>>,
    summaries: HashMap<(String, String), StoredSummary>,
    pub(super) codex_switchable: HashSet<String>,
}

impl FocusedAccounts {
    fn by_id(&mut self, driver: &str, id: &str) -> Option<T3CodeBindableAccountView> {
        let key = (driver.to_owned(), id.to_owned());
        if let Some(account) = self.accounts.get(&key) {
            return account.clone();
        }
        let account = if driver == DRIVER_CODEX
            && id == codex_instance::CODEX_API_SERVICE_BIND_ACCOUNT_ID
        {
            self.codex_switchable.insert(id.to_owned());
            Some(codex_api_service_account())
        } else if matches!(driver, extensions::PLATFORM_WORKBUDDY_AI | extensions::PLATFORM_WORKBUDDY) {
            // Both have dedicated stores outside the desktop account index.
            extensions::load_extra_bindable_account(driver, id).filter(|account| account.id == id)
        } else {
            let summary = self.summaries.remove(&key).or_else(|| {
                self.read_summaries(driver, AccountSummaryMatch::Id(id))
                    .into_iter()
                    .next()
            });
            summary.and_then(|summary| self.project(driver, summary))
        };
        self.accounts.insert(key, account.clone());
        account
    }

    fn read_summaries(&self, driver: &str, matcher: AccountSummaryMatch<'_>) -> Vec<StoredSummary> {
        let result = lookup_summaries(driver, matcher);
        if let Err(error) = &result {
            crate::modules::logger::log_warn(&format!(
                "[T3 Code] Could not look up {driver} account summaries: {error}"
            ));
        }
        result.unwrap_or_default()
    }

    fn project(
        &mut self,
        driver: &str,
        summary: StoredSummary,
    ) -> Option<T3CodeBindableAccountView> {
        let id = summary.id.clone();
        let account = match driver {
            DRIVER_CODEX => {
                let account = codex_account::read_account_from_saved_summary(summary)?;
                let eligible =
                    codex_switch_eligibility(&account) == CodexSwitchEligibility::Eligible;
                let view = build_codex_bindable_account(account)?;
                if eligible && view.id == id {
                    self.codex_switchable.insert(id.clone());
                }
                Some(view)
            }
            DRIVER_ANTIGRAVITY => {
                let mut account = account::load_account(&id).ok()?;
                let _ = crate::modules::quota_cache::apply_cached_quota(&mut account, "authorized");
                build_antigravity_bindable_account(account)
            }
            DRIVER_CLAUDE => build_claude_bindable_account(claude_account::load_account(&id)?),
            _ => extensions::load_extra_bindable_account(driver, &id),
        };
        account.filter(|account| account.id == id)
    }

    fn matching_email(
        &mut self,
        driver: &str,
        email: &str,
        mut matches: impl FnMut(&T3CodeBindableAccountView) -> bool,
    ) -> Option<T3CodeBindableAccountView> {
        let email = email.trim().to_ascii_lowercase();
        if email.is_empty() {
            return None;
        }
        let email_key = (driver.to_owned(), email.clone());
        let ids = if let Some(ids) = self.email_ids.get(&email_key) {
            ids.clone()
        } else {
            let ids = if driver == extensions::PLATFORM_WORKBUDDY {
                // Display names are not a CLI identity. Only exact persisted IDs can bind.
                Vec::new()
            } else if driver == extensions::PLATFORM_WORKBUDDY_AI {
                crate::modules::workbuddy_ai_account::account_ids_for_email(&email)
                    .unwrap_or_default()
            } else {
                self.read_summaries(driver, AccountSummaryMatch::Email(&email))
                    .into_iter()
                    .map(|summary| {
                        let key = (driver.to_owned(), summary.id.clone());
                        if !self.accounts.contains_key(&key) {
                            self.summaries.insert(key.clone(), summary);
                        }
                        key.1
                    })
                    .collect()
            };
            self.email_ids.insert(email_key, ids.clone());
            ids
        };
        unique_account(
            ids.iter()
                .filter_map(|id| self.by_id(driver, id))
                .filter(|account| matches(account)),
        )
    }

    pub(super) fn into_views(self) -> HashMap<String, Vec<T3CodeBindableAccountView>> {
        let mut views: HashMap<String, Vec<T3CodeBindableAccountView>> = HashMap::new();
        for ((driver, _), account) in self.accounts {
            if let Some(account) = account {
                views.entry(driver).or_default().push(account);
            }
        }
        views
    }
}

fn lookup_summaries(
    driver: &str,
    matcher: AccountSummaryMatch<'_>,
) -> Result<Vec<StoredSummary>, String> {
    use crate::models::{
        account::AccountIndex,
        claude::ClaudeAccountIndex,
        codebuddy::CodebuddyAccountIndex,
        grok::GrokAccountIndex,
        minimax_code::MinimaxCodeAccountIndex,
        qoder::{QoderAccountIndex, QoderCnAccountIndex},
    };
    use extensions::*;
    fn read<T: IndexDocument>(
        root: PathBuf,
        legacy: Option<&str>,
        matcher: AccountSummaryMatch<'_>,
    ) -> Result<Vec<StoredSummary>, String> {
        let mut store = IndexStore::<T>::new(root.clone());
        if let Some(legacy) = legacy {
            store = store.with_legacy_path(&root.join(legacy));
        }
        store.matching_summaries(matcher, schedule_email_index)
    }
    if driver == DRIVER_CODEX {
        return codex_account::matching_saved_account_summaries(matcher, schedule_email_index);
    }
    let root = account::get_data_dir()?;
    match driver {
        DRIVER_ANTIGRAVITY => read::<AccountIndex>(root, None, matcher),
        DRIVER_CLAUDE => read::<ClaudeAccountIndex>(root, None, matcher),
        PLATFORM_CODEBUDDY => read::<CodebuddyAccountIndex>(root, None, matcher),
        PLATFORM_CODEBUDDY_CN => {
            read::<CodebuddyAccountIndex>(root, Some("codebuddy_cn_accounts.json"), matcher)
        }
        PLATFORM_GROK => read::<GrokAccountIndex>(root, None, matcher),
        PLATFORM_MINIMAXCODE => read::<MinimaxCodeAccountIndex>(root, None, matcher),
        PLATFORM_QODER => read::<QoderAccountIndex>(root, None, matcher),
        PLATFORM_QODER_CN => read::<QoderCnAccountIndex>(root, None, matcher),
        _ => Ok(Vec::new()),
    }
}

pub(super) enum Candidates<'a> {
    All(&'a [T3CodeBindableAccountView]),
    Focused(&'a str, &'a mut FocusedAccounts),
}

impl Candidates<'_> {
    pub(super) fn by_id(&mut self, id: &str) -> Option<T3CodeBindableAccountView> {
        match self {
            Self::All(accounts) => accounts.iter().find(|account| account.id == id).cloned(),
            Self::Focused(driver, accounts) => accounts.by_id(driver, id),
        }
    }

    pub(super) fn matching_email(
        &mut self,
        email: &str,
        mut matches: impl FnMut(&T3CodeBindableAccountView) -> bool,
    ) -> Option<T3CodeBindableAccountView> {
        match self {
            Self::All(accounts) => {
                unique_account(accounts.iter().filter(|account| matches(account)).cloned())
            }
            Self::Focused(driver, accounts) => accounts.matching_email(driver, email, matches),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focused_accounts_resolve_only_ids_and_observed_email_in_the_instance_platform() {
        const TEST_ROOT: &str = "COCKPIT_T3_FOCUSED_LOOKUP_TEST_ROOT";
        let Some(root) = std::env::var_os(TEST_ROOT) else {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().canonicalize().unwrap();
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x08000000);
            }
            let output = command
                .arg("--exact")
                .arg(std::thread::current().name().unwrap())
                .env(TEST_ROOT, &root)
                .env("COCKPIT_TOOLS_TEST_DATA_DIR", &root)
                .output()
                .unwrap();
            assert!(
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        };
        let root = PathBuf::from(root);
        assert_eq!(account::get_data_dir().unwrap(), root);

        use crate::models::codebuddy::{CodebuddyAccount, CodebuddyAccountIndex};
        let mut index = CodebuddyAccountIndex::new();
        let dir = root.join("codebuddy_accounts");
        fs::create_dir_all(&dir).unwrap();
        for (id, email, tenant) in [
            ("bound", "Case@example.invalid", Some("team")),
            ("other-team", "case@example.invalid", Some("other")),
            ("third-team", "case@example.invalid", Some("third")),
            ("unrelated", "unrelated@example.invalid", None),
        ] {
            let account: CodebuddyAccount = serde_json::from_value(json!({
                "id": id, "email": email, "enterprise_id": tenant,
                "access_token": "synthetic", "created_at": 1, "last_used": 1,
            }))
            .unwrap();
            index.accounts.push(account.summary());
            let encoded = crate::modules::secure_account_storage::serialize_account_file(
                "codebuddy",
                &account,
            )
            .unwrap();
            fs::write(dir.join(format!("{id}.json")), encoded).unwrap();
        }
        let store = IndexStore::new(root.clone());
        store.replace(&index).unwrap();

        let driver = extensions::PLATFORM_CODEBUDDY;
        let mut state = FocusedAccounts::default();
        let mut candidates = Candidates::Focused(driver, &mut state);
        assert_eq!(candidates.by_id("bound").unwrap().id, "bound");
        assert!(state.email_ids.is_empty());
        assert_eq!(state.accounts.len(), 1);

        let mut candidates = Candidates::Focused(driver, &mut state);
        assert!(candidates
            .matching_email("CASE@example.invalid", |_| true)
            .is_none());
        assert_eq!(state.accounts.len(), 2);
        assert!(!state
            .accounts
            .contains_key(&(driver.to_owned(), "unrelated".to_owned())));

        let mut candidates = Candidates::Focused(driver, &mut state);
        let account = candidates
            .matching_email("cAse@example.invalid", |account| account.id == "bound")
            .unwrap();
        assert_eq!(account.id, "bound");
        assert_eq!(state.email_ids.len(), 1);
        // A narrower identity filter must check the remaining same-email
        // candidate before proving uniqueness. Unrelated emails stay unopened.
        assert_eq!(state.accounts.len(), 3);
        assert!(!state
            .accounts
            .contains_key(&(driver.to_owned(), "unrelated".to_owned())));

        let instance_id = "my-codebuddy-provider";
        let state_dir = root.join("t3-state");
        let provider_home = extensions::cockpit_provider_dir(&state_dir, driver, instance_id);
        fs::create_dir_all(&provider_home).unwrap();
        fs::write(
            provider_home.join("binding-meta.json"),
            json!({"accountId": "bound", "email": "case@example.invalid"}).to_string(),
        )
        .unwrap();
        let mut state = FocusedAccounts::default();
        let mut candidates = Candidates::Focused(driver, &mut state);
        let (binding, _) = extensions::detect_extended_bound_account(
            &state_dir,
            instance_id,
            driver,
            None,
            &PersistedBindingsMap::new(),
            &mut candidates,
        );
        assert_eq!(binding.unwrap().id, "bound");
        assert!(state.email_ids.is_empty());
        assert_eq!(state.accounts.len(), 1);

        let workbuddy_ai = extensions::PLATFORM_WORKBUDDY_AI;
        let uid = "synthetic-user";
        let identity = serde_json::to_vec(&(uid, None::<&str>)).unwrap();
        let id = format!("workbuddy_ai_{:x}", Sha256::digest(identity));
        let update = |email: &str| {
            crate::modules::workbuddy_ai_account::import_json(
                &json!({
                    "id": id, "email": email,
                    "access_token": "synthetic", "created_at": 1, "last_used": 1,
                    "auth_raw": {"account": {"uid": uid}, "auth": {"accessToken": "synthetic"}}
                })
                .to_string(),
            )
            .unwrap();
        };
        update("old@example.invalid");
        let lookup =
            |email| FocusedAccounts::default().matching_email(workbuddy_ai, email, |_| true);
        assert_eq!(lookup("old@example.invalid").unwrap().id, id);
        update("updated@example.invalid");
        assert!(lookup("old@example.invalid").is_none());
        assert_eq!(lookup("updated@example.invalid").unwrap().id, id);
        crate::modules::workbuddy_ai_account::delete(vec![id]).unwrap();
        assert!(lookup("updated@example.invalid").is_none());
    }

    #[test]
    fn runtime_match_checks_workspace_and_keeps_duplicate_email_ambiguous() {
        let oauth = |id: &str, workspace: &str| {
            let mut account = codex_api_service_account();
            account.id = id.to_owned();
            account.email = "Team@example.invalid".to_owned();
            account.workspace_id = Some(workspace.to_owned());
            account.auth_mode = "oauth".to_owned();
            account.is_api_service = false;
            account
        };
        let accounts = [oauth("a", "one"), oauth("b", "two")];
        let mut candidates = Candidates::All(&accounts);
        let mut runtime: T3CodeProviderRuntimeView = serde_json::from_value(json!({
            "instanceId": "codex", "modelCount": 0, "matchesGateway": false,
            "accountEmail": "team@example.invalid"
        }))
        .unwrap();
        assert!(
            uniquely_matched_runtime_account(DRIVER_CODEX, Some(&runtime), &mut candidates,)
                .is_none()
        );
        runtime.workspace_id = Some("two".to_owned());
        assert_eq!(
            uniquely_matched_runtime_account(DRIVER_CODEX, Some(&runtime), &mut candidates)
                .unwrap()
                .id,
            "b"
        );
    }
}
