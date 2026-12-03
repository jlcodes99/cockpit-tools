//! Compile the real async refresh orchestration with only its fetch boundary mocked.
pub use crate::codex_account;
use std::{
    collections::VecDeque,
    sync::{LazyLock, Mutex},
};

#[derive(Default)]
pub(crate) struct FetchState {
    pub results: VecDeque<Result<Vec<crate::workbuddy_model_probe::WorkbuddyCloudModel>, String>>,
    pub after_fetch: Option<Box<dyn FnOnce() + Send>>,
    pub calls: usize,
}
pub(crate) static FETCH: LazyLock<Mutex<FetchState>> =
    LazyLock::new(|| Mutex::new(FetchState::default()));

pub mod workbuddy_model_probe {
    pub(crate) async fn fetch_cloud_models(
        source: &crate::models::workbuddy::WorkbuddyAccount,
    ) -> Result<Vec<crate::workbuddy_model_probe::WorkbuddyCloudModel>, String> {
        assert!(
            source.access_token.starts_with("synthetic"),
            "synthetic sources only"
        );
        let (result, hook) = {
            let mut state = super::FETCH.lock().unwrap();
            state.calls += 1;
            (
                state
                    .results
                    .pop_front()
                    .expect("explicit synthetic fetch outcome required"),
                state.after_fetch.take(),
            )
        };
        if let Some(hook) = hook {
            hook();
        }
        result
    }
}

#[path = "../../src-tauri/src/modules/codex_workbuddy_models.rs"]
pub mod codex_workbuddy_models;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog_host::{install_fixture, FIXTURE_LOCK, STORE};

    fn outcome(result: Result<Vec<&str>, &str>, hook: Option<Box<dyn FnOnce() + Send>>) {
        let models = result
            .map(|ids| {
                ids.into_iter()
                    .map(|id| crate::workbuddy_model_probe::WorkbuddyCloudModel {
                        id: id.into(),
                        name: None,
                        credits: None,
                        description: None,
                        supports_images: false,
                        is_default: false,
                    })
                    .collect()
            })
            .map_err(str::to_string);
        *FETCH.lock().unwrap() = FetchState {
            results: VecDeque::from([models]),
            after_fetch: hook,
            calls: 0,
        };
    }

    #[tokio::test]
    async fn refresh_uses_real_save_and_preserves_latest_non_model_metadata() {
        let _guard = FIXTURE_LOCK.lock().unwrap();
        let (expected, source) = install_fixture();
        outcome(
            Ok(vec!["selected-default", "actual-second"]),
            Some(Box::new(|| {
                let mut store = STORE.lock().unwrap();
                let current = store.accounts.get_mut("synthetic-link").unwrap();
                current.account_name = Some("Edited while fetching".into());
                current.egress_proxy_url = Some("http://new-synthetic.invalid:2".into());
                current.quota_marker = 51;
            })),
        );
        let saved = codex_workbuddy_models::refresh_account(expected.id)
            .await
            .unwrap();
        assert_eq!(
            saved.api_model_catalog,
            ["selected-default", "actual-second", "workbuddy-default"]
        );
        assert_eq!(
            saved.workbuddy_model_catalog_scope,
            Some(codex_account::workbuddy_model_catalog_scope(&source))
        );
        assert_eq!(saved.account_name.as_deref(), Some("Edited while fetching"));
        assert_eq!(
            saved.egress_proxy_url.as_deref(),
            Some("http://new-synthetic.invalid:2")
        );
        assert_eq!(saved.quota_marker, 51);
        assert_eq!(
            saved.api_startup_model.as_deref(),
            Some("workbuddy-default")
        );
        assert_eq!(saved.api_model_mappings, ["synthetic-user-mapping"]);
        assert_eq!(STORE.lock().unwrap().writes, 1);
        assert_eq!(FETCH.lock().unwrap().calls, 1);
    }

    #[tokio::test]
    async fn refresh_fetch_failure_and_empty_result_leave_existing_catalog_unchanged() {
        let _guard = FIXTURE_LOCK.lock().unwrap();
        for (result, expected_error) in [
            (
                Err("synthetic fetch failed"),
                "WORKBUDDY_MODEL_CATALOG_FETCH_FAILED",
            ),
            (Ok(Vec::new()), "WORKBUDDY_MODEL_CATALOG_EMPTY"),
        ] {
            let (before, _) = install_fixture();
            outcome(result, None);
            let error = codex_workbuddy_models::refresh_account(before.id.clone())
                .await
                .unwrap_err();
            assert_eq!(error, expected_error);
            let store = STORE.lock().unwrap();
            assert_eq!(store.accounts[&before.id], before);
            assert_eq!(store.writes, 0);
        }
    }

    #[tokio::test]
    async fn refresh_rejects_concurrent_catalog_edit_deletion_and_enterprise_change() {
        let _guard = FIXTURE_LOCK.lock().unwrap();
        for case in 0..3 {
            let (before, _) = install_fixture();
            outcome(
                Ok(vec!["fetched-model"]),
                Some(Box::new(move || {
                    let mut store = STORE.lock().unwrap();
                    match case {
                        0 => {
                            store
                                .accounts
                                .get_mut("synthetic-link")
                                .unwrap()
                                .api_model_catalog = vec!["manual-edit".into()]
                        }
                        1 => {
                            store.accounts.remove("synthetic-link");
                        }
                        _ => {
                            store
                                .sources
                                .get_mut("synthetic-source")
                                .unwrap()
                                .enterprise_id = Some("other-team".into())
                        }
                    }
                })),
            );
            let error = codex_workbuddy_models::refresh_account(before.id.clone())
                .await
                .unwrap_err();
            assert_eq!(error, "WORKBUDDY_MODEL_CATALOG_ACCOUNT_CHANGED");
            let store = STORE.lock().unwrap();
            assert_eq!(store.writes, 0);
            if case == 0 {
                assert_eq!(
                    store.accounts[&before.id].api_model_catalog,
                    ["manual-edit"]
                );
            }
            if case == 1 {
                assert!(!store.accounts.contains_key(&before.id));
            }
        }
    }

    #[tokio::test]
    async fn refresh_rejects_expired_or_unlinked_source_before_fetch() {
        let _guard = FIXTURE_LOCK.lock().unwrap();
        for case in 0..3 {
            let (before, _) = install_fixture();
            outcome(Ok(vec!["must-not-fetch"]), None);
            {
                let mut store = STORE.lock().unwrap();
                match case {
                    0 => {
                        store
                            .sources
                            .get_mut("synthetic-source")
                            .unwrap()
                            .expires_at = Some(1)
                    }
                    1 => {
                        store.sources.remove("synthetic-source");
                    }
                    _ => {
                        store
                            .accounts
                            .get_mut(&before.id)
                            .unwrap()
                            .api_credential_kind = Some("ordinary-api-key".into())
                    }
                }
            }
            assert!(codex_workbuddy_models::refresh_account(before.id)
                .await
                .is_err());
            assert_eq!(FETCH.lock().unwrap().calls, 0);
            assert_eq!(STORE.lock().unwrap().writes, 0);
        }
    }

    #[tokio::test]
    async fn refresh_save_failure_propagates_without_mutating_store() {
        let _guard = FIXTURE_LOCK.lock().unwrap();
        let (before, _) = install_fixture();
        STORE.lock().unwrap().reject_save = true;
        outcome(Ok(vec!["actual-model"]), None);
        assert_eq!(
            codex_workbuddy_models::refresh_account(before.id.clone())
                .await
                .unwrap_err(),
            "SYNTHETIC_SAVE_REJECTED"
        );
        let store = STORE.lock().unwrap();
        assert_eq!(store.accounts[&before.id], before);
        assert_eq!(store.writes, 0);
    }
}
