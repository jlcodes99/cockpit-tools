use super::*;

struct MutationFixture {
    dir: tempfile::TempDir,
    previous: Option<std::ffi::OsString>,
}

impl MutationFixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let previous = std::env::var_os("COCKPIT_TOOLS_TEST_DATA_DIR");
        std::env::set_var("COCKPIT_TOOLS_TEST_DATA_DIR", dir.path());
        Self { dir, previous }
    }

    fn account(&self) -> Account {
        let mut account = Account::new(
            "mutation-fixture".into(),
            "mutation@example.invalid".into(),
            TokenData::new(
                "old-access".into(),
                "old-refresh".into(),
                3600,
                None,
                None,
                None,
            ),
        );
        account.notes = Some("original note".into());
        save_new_account(&account).unwrap();
        account
    }

    fn path(&self, account: &Account) -> PathBuf {
        self.dir
            .path()
            .join("accounts")
            .join(format!("{}.json", account.id))
    }
}

impl Drop for MutationFixture {
    fn drop(&mut self) {
        match &self.previous {
            Some(value) => std::env::set_var("COCKPIT_TOOLS_TEST_DATA_DIR", value),
            None => std::env::remove_var("COCKPIT_TOOLS_TEST_DATA_DIR"),
        }
    }
}

fn concurrent_edits(account: &Account) -> Account {
    let mut latest = account.clone();
    latest.notes = Some("edited while refreshing".into());
    latest.tags = vec!["new-tag".into()];
    let mut quota = QuotaData::new();
    quota.add_model("gemini-4-hydrogen".into(), None, 73, "new-reset".into());
    latest.quota = Some(quota);
    latest.disabled = true;
    latest.disabled_reason = Some("verification_required".into());
    latest.disabled_at = Some(1234);
    latest.quota_error = Some(QuotaErrorInfo {
        code: Some(403),
        message: "new verification state".into(),
        reason: Some("VALIDATION_REQUIRED".into()),
        validation_url: None,
        timestamp: 1234,
    });
    latest.egress_proxy_url = Some("http://127.0.0.1:8080".into());
    latest.token.project_id = Some("new-project".into());
    latest.token.is_gcp_tos = Some(true);
    latest.token.session_id = Some("new-session".into());
    latest.last_used += 1;
    latest.last_switched_at = Some(latest.last_used);
    save_account(&latest).unwrap();
    latest
}

#[test]
fn refreshed_token_preserves_concurrent_account_edits() {
    let _lock = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let fixture = MutationFixture::new();
    let original = fixture.account();
    let mut expected = concurrent_edits(&original);
    let mut refreshed = original.token.clone();
    refreshed.access_token = "fresh-access".into();
    refreshed.refresh_token = "rotated-refresh".into();
    refreshed.expiry_timestamp += 3600;
    refreshed.id_token = Some("fresh-id".into());
    refreshed.granted_scopes = Some("fresh-scope".into());
    expected.token.access_token = "fresh-access".into();
    expected.token.refresh_token = "rotated-refresh".into();
    expected.token.expiry_timestamp = refreshed.expiry_timestamp;
    expected.token.id_token = Some("fresh-id".into());
    expected.token.granted_scopes = Some("fresh-scope".into());

    let merged = save_refreshed_account_token(&original, refreshed).unwrap();

    assert_eq!(
        serde_json::to_value(&merged).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
    assert_eq!(
        serde_json::to_value(load_account(&original.id).unwrap()).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
}

#[test]
fn superseded_refresh_returns_latest_credentials_without_overwriting_them() {
    let _lock = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let fixture = MutationFixture::new();
    for field in ["access", "refresh", "expiry", "id", "client"] {
        let original = fixture.account();
        let mut latest = concurrent_edits(&original);
        match field {
            "access" => latest.token.access_token = "newer-login-access".into(),
            "refresh" => latest.token.refresh_token = "newer-login-refresh".into(),
            "expiry" => latest.token.expiry_timestamp += 7200,
            "id" => latest.token.id_token = Some("newer-id".into()),
            "client" => latest.token.oauth_client_key = Some("newer-client".into()),
            _ => unreachable!(),
        }
        save_account(&latest).unwrap();
        let mut refreshed = original.token.clone();
        refreshed.access_token = "late-refresh-access".into();

        let merged = save_refreshed_account_token(&original, refreshed).unwrap();

        assert_eq!(
            serde_json::to_value(merged).unwrap(),
            serde_json::to_value(&latest).unwrap(),
            "{field}"
        );
        assert_eq!(
            serde_json::to_value(load_account(&original.id).unwrap()).unwrap(),
            serde_json::to_value(latest).unwrap(),
            "{field}"
        );
    }
}

#[test]
fn scope_only_refresh_is_persisted_without_replacing_other_fields() {
    let _lock = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let fixture = MutationFixture::new();
    let original = fixture.account();
    let mut expected = concurrent_edits(&original);
    let mut refreshed = original.token.clone();
    refreshed.granted_scopes = Some("aicode".into());
    expected.token.granted_scopes = Some("aicode".into());

    let merged = save_refreshed_account_token(&original, refreshed).unwrap();

    assert_eq!(
        serde_json::to_value(merged).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
    assert_eq!(
        serde_json::to_value(load_account(&original.id).unwrap()).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
}

#[test]
fn unchanged_refresh_returns_concurrent_project_metadata() {
    let _lock = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let fixture = MutationFixture::new();
    let original = fixture.account();
    let latest = concurrent_edits(&original);

    let merged = save_refreshed_account_token(&original, original.token.clone()).unwrap();

    assert_eq!(
        serde_json::to_value(merged).unwrap(),
        serde_json::to_value(latest).unwrap()
    );
}

#[test]
fn token_refresh_rejects_recreated_or_deleted_accounts() {
    let _lock = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let fixture = MutationFixture::new();
    for changed_generation in [false, true] {
        let original = fixture.account();
        let mut replacement = original.clone();
        if changed_generation {
            replacement.storage_generation = Some("replacement-generation".into());
        } else {
            replacement.created_at += 1;
        }
        replacement.notes = Some("replacement account".into());
        save_new_account(&replacement).unwrap();
        assert!(save_refreshed_account_token(&original, original.token.clone()).is_err());
        assert_eq!(load_account(&original.id).unwrap().notes, replacement.notes);
    }
    let original = fixture.account();
    fs::remove_file(fixture.path(&original)).unwrap();
    assert!(save_refreshed_account_token(&original, original.token.clone()).is_err());
    assert!(!fixture.path(&original).exists());
}

#[test]
fn oauth_note_completion_preserves_concurrent_account_edits() {
    let _lock = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let fixture = MutationFixture::new();
    let mut original = fixture.account();
    let mut expected = concurrent_edits(&original);
    expected.token.access_token = "newer-access".into();
    save_account(&expected).unwrap();
    expected.notes = Some("OAuth form note".into());

    apply_account_note_after_oauth(
        &mut original,
        AccountNoteUpdate {
            note: Some(" OAuth form note ".into()),
            ..Default::default()
        },
    )
    .unwrap();

    assert_eq!(
        serde_json::to_value(original).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
    assert_eq!(
        serde_json::to_value(load_account(&expected.id).unwrap()).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
}

#[test]
fn oauth_note_completion_rejects_recreated_account_identity() {
    let _lock = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let fixture = MutationFixture::new();
    for changed_generation in [false, true] {
        let mut original = fixture.account();
        let mut replacement = original.clone();
        if changed_generation {
            replacement.storage_generation = Some("replacement-generation".into());
        } else {
            replacement.created_at += 1;
        }
        replacement.notes = Some("replacement account".into());
        save_new_account(&replacement).unwrap();
        assert!(apply_account_note_after_oauth(
            &mut original,
            AccountNoteUpdate {
                note: Some("stale OAuth note".into()),
                ..Default::default()
            }
        )
        .is_err());
        assert_eq!(
            load_account(&replacement.id).unwrap().notes,
            replacement.notes
        );
    }
}

#[test]
fn note_update_respects_the_shared_account_write_lock() {
    let _lock = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let fixture = MutationFixture::new();
    let original = fixture.account();
    let writer = lock_account_index().unwrap();

    assert!(update_account_notes(&original.id, "blocked note".into()).is_err());
    assert_eq!(load_account(&original.id).unwrap().notes, original.notes);
    drop(writer);
    assert_eq!(
        update_account_notes(&original.id, "new note".into())
            .unwrap()
            .notes
            .as_deref(),
        Some("new note")
    );
}

#[test]
fn tag_update_respects_the_shared_account_write_lock() {
    let _lock = crate::modules::test_support::env_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let fixture = MutationFixture::new();
    let original = fixture.account();
    let writer = lock_account_index().unwrap();

    assert!(update_account_tags(&original.id, vec!["blocked".into()]).is_err());
    assert!(load_account(&original.id).unwrap().tags.is_empty());
    drop(writer);
    assert_eq!(
        update_account_tags(&original.id, vec![" New-Tag ".into()])
            .unwrap()
            .tags,
        ["new-tag"]
    );
}
