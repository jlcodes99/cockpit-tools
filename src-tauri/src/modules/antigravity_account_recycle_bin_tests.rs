use super::*;
use crate::models::{QuotaData, TokenData};
use crate::modules::{account, account_groups_store};

fn with_storage(test: impl FnOnce(&Path)) {
    let _lock = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let root = tempfile::tempdir().unwrap();
    let previous = std::env::var_os("COCKPIT_TOOLS_TEST_DATA_DIR");
    struct RestoreEnv(Option<std::ffi::OsString>);
    impl Drop for RestoreEnv {
        fn drop(&mut self) {
            const KEY: &str = "COCKPIT_TOOLS_TEST_DATA_DIR";
            match &self.0 {
                Some(value) => std::env::set_var(KEY, value),
                None => std::env::remove_var(KEY),
            }
            super::super::invalidate_list_accounts_cache();
        }
    }
    let _restore = RestoreEnv(previous);
    std::env::set_var("COCKPIT_TOOLS_TEST_DATA_DIR", root.path());
    super::super::invalidate_list_accounts_cache();
    test(root.path());
}

fn add(email: &str, refresh: &str) -> Account {
    account::upsert_account(
        email.into(),
        None,
        TokenData::new("access".into(), refresh.into(), 3600, None, None, None),
    )
    .unwrap()
}

#[test]
fn round_trip_preserves_credentials_and_metadata_and_rejects_stale_updates() {
    with_storage(|_| {
        let mut before = add("recycle@example.invalid", "private-refresh-token");
        before.disabled = true;
        before.tags = vec!["work".into()];
        before.notes = Some("private-note".into());
        let mut quota = QuotaData::new();
        quota.subscription_tier = Some("g1-ultra-tier".into());
        before.quota = Some(quota);
        account::save_account(&before).unwrap();
        let groups = account_groups_store::store(account_groups_store::ANTIGRAVITY).unwrap();
        groups
            .replace_json(
                &serde_json::json!([{"id":"demo", "accountIds":[before.id]}]).to_string(),
                None,
            )
            .unwrap();

        account::delete_account(&before.id).unwrap();
        assert!(account::list_accounts().unwrap().is_empty());
        assert!(account::save_account(&before).is_err());
        assert!(groups.groups_for_member(&before.id).unwrap().is_empty());
        let entry = list().unwrap().pop().unwrap();
        assert_eq!(entry.plan_type.as_deref(), Some("g1-ultra-tier"));
        let content = fs::read_to_string(recycle_path(&entry.id).unwrap()).unwrap();
        assert!(!content.contains("private-refresh-token"));
        assert!(!content.contains("private-note"));

        restore(&entry.id).unwrap();
        let restored = account::load_account(&before.id).unwrap();
        let mut expected = serde_json::to_value(&before).unwrap();
        expected["storage_generation"] = serde_json::json!(entry.id);
        assert_eq!(serde_json::to_value(&restored).unwrap(), expected);
        assert!(account::get_current_account_id().unwrap().is_none());
        assert!(groups.groups_for_member(&before.id).unwrap().is_empty());
        assert!(account::save_account(&before).is_err());
        assert!(account::update_account_quota(&before, QuotaData::new()).is_err());
        assert!(list().unwrap().is_empty());
    });
}

#[test]
fn export_uses_archived_credentials_and_permanent_deletion_keeps_reimport() {
    with_storage(|root| {
        let first = add("reimport@example.invalid", "old-refresh");
        let pending = account::create_pending_oauth_account(
            "pending@example.invalid".into(),
            account::AccountNoteUpdate {
                note: Some("saved note".into()),
                ..Default::default()
            },
        )
        .unwrap();
        account::delete_accounts(&[first.id.clone(), pending.id.clone()]).unwrap();
        let entries = list().unwrap();
        assert_eq!(entries.len(), 2);
        let entry = entries
            .iter()
            .find(|entry| entry.account_id == first.id)
            .unwrap();
        let reimported = add("reimport@example.invalid", "new-refresh");
        assert!(restore(&entry.id).is_err());
        let destination = tempfile::tempdir().unwrap();
        let file = destination.path().join("export.json");
        let ids: Vec<_> = entries.iter().map(|entry| entry.id.clone()).collect();
        assert!(export(&ids, root.join("export.json").to_str().unwrap()).is_err());
        export(&ids, file.to_str().unwrap()).unwrap();
        let content = fs::read_to_string(file).unwrap();
        assert!(content.contains("old-refresh"));
        assert!(content.contains("saved note"));
        assert!(!content.contains("new-refresh"));
        let invalid_ids = [entry.id.clone(), Uuid::new_v4().to_string()];
        assert!(export(
            &invalid_ids,
            destination.path().join("missing.json").to_str().unwrap()
        )
        .is_err());
        assert!(!destination.path().join("missing.json").exists());

        delete(&entry.id).unwrap();
        assert_eq!(list().unwrap().len(), 1);
        assert_eq!(
            account::load_account(&reimported.id)
                .unwrap()
                .token
                .refresh_token,
            "new-refresh"
        );
        let pending_entry = list().unwrap().pop().unwrap();
        restore(&pending_entry.id).unwrap();
        assert!(account::load_account(&pending.id).unwrap().pending_oauth);
    });
}

#[test]
fn archive_write_failure_does_not_remove_account() {
    with_storage(|_| {
        let before = add("archive-failure@example.invalid", "refresh");
        fs::write(recycle_dir().unwrap(), "blocks directory creation").unwrap();
        assert!(account::delete_account(&before.id).is_err());
        assert_eq!(account::list_accounts().unwrap()[0].id, before.id);
        assert_eq!(
            account::load_account(&before.id)
                .unwrap()
                .token
                .refresh_token,
            "refresh"
        );
        assert!(delete("../outside").is_err());
    });
}

#[test]
fn permanent_delete_finishes_removing_an_interrupted_move() {
    with_storage(|_| {
        let original = add("interrupted@example.invalid", "private-refresh");
        account::delete_account(&original.id).unwrap();
        let entry = list().unwrap().pop().unwrap();
        // Reproduce a stop after the detail was removed, before the index commit.
        let mut index = account::load_account_index().unwrap();
        index.accounts.push(AccountSummary {
            id: original.id.clone(),
            email: original.email,
            name: None,
            created_at: original.created_at,
            last_used: original.last_used,
        });
        index.current_account_id = Some(original.id);
        super::super::save_account_index(&index).unwrap();

        delete(&entry.id).unwrap();
        assert!(list().unwrap().is_empty());
        assert!(account::list_accounts().unwrap().is_empty());
        assert!(account::get_current_account_id().unwrap().is_none());
    });
}

#[test]
fn batch_command_archives_each_selected_account_once() {
    with_storage(|_| {
        tauri::async_runtime::block_on(async {
            use crate::commands::{account::start_antigravity_batch_delete, codex};
            let first = add("batch-first@example.invalid", "one");
            let second = add("batch-second@example.invalid", "two");
            let job = start_antigravity_batch_delete(vec![first.id.clone(), second.id, first.id])
                .await
                .unwrap();
            let job = serde_json::to_value(job).unwrap();
            let job_id = job["jobId"].as_str().unwrap().to_string();
            let completed = tokio::time::timeout(std::time::Duration::from_secs(5), async {
                loop {
                    let job = codex::get_codex_batch_delete(job_id.clone()).await.unwrap();
                    let job = serde_json::to_value(job).unwrap();
                    if job["status"] != "running" {
                        break job;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            assert_eq!(completed["status"], "completed");
            assert_eq!(completed["total"], 2);
            assert_eq!(completed["completed"], 2);
            assert_eq!(list().unwrap().len(), 2);
            assert!(account::list_accounts().unwrap().is_empty());
            codex::clear_codex_batch_delete(job_id).await.unwrap();
        });
    });
}
