use super::*;

fn fixture(workspace: &str, user: &str, org: &str, generation: &str) -> CodexTokens {
    fixture_with_email("same@example.invalid", workspace, user, org, generation)
}

pub(crate) fn fixture_with_email(
    email: &str,
    workspace: &str,
    user: &str,
    org: &str,
    generation: &str,
) -> CodexTokens {
    let data = serde_json::json!({
        "email": email, "exp": 4102444800_i64,
        "https://api.openai.com/auth": {
            "chatgpt_user_id":user, "account_id":workspace, "organization_id":org,
            "chatgpt_plan_type":"team",
        }
    });
    let token = format!(
        "header.{}.{generation}",
        URL_SAFE_NO_PAD.encode(data.to_string())
    );
    CodexTokens {
        access_token: token.clone(),
        id_token: token,
        refresh_token: Some(generation.into()),
    }
}

#[test]
fn same_email_reauthorization_never_replaces_a_sibling_workspace() {
    const CHILD: &str = "COCKPIT_TEST_REAUTH_WORKSPACES";
    let Some(root) = std::env::var_os(CHILD) else {
        let dir = tempfile::tempdir().unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            child.creation_flags(0x08000000);
        }
        let output = child
            .arg("same_email_reauthorization_never_replaces_a_sibling_workspace")
            .env(CHILD, dir.path())
            .env("COCKPIT_TOOLS_TEST_DATA_DIR", dir.path())
            .env("COCKPIT_TOOLS_DATA_DIR", dir.path())
            .env("CODEX_HOME", dir.path().join("profile"))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    };
    let root = PathBuf::from(root);
    assert_eq!(account::get_data_dir().unwrap(), root);
    let mut a = upsert_account(fixture("A", "u", "org", "a1")).unwrap();
    let mut b = upsert_account(fixture("B", "u", "org", "b1")).unwrap();
    assert_ne!(a.id, b.id);
    a.account_name = Some("First".into());
    b.account_name = Some("Second".into());
    save_account(&a).unwrap();
    save_account(&b).unwrap();
    let mut index = load_account_index();
    index.current_account_id = Some(b.id.clone());
    save_account_index(&index).unwrap();
    let snapshot = || {
        (
            serde_json::to_vec(&read_saved_account_index().unwrap().unwrap()).unwrap(),
            [&a, &b].map(|account| {
                fs::read(get_accounts_dir().join(format!("{}.json", account.id))).unwrap()
            }),
        )
    };
    let initial = snapshot();
    for (workspace, user, org) in [
        ("B", "u", "org"),
        ("C", "u", "org"),
        ("A", "u", "other"),
        ("A", "other", "org"),
    ] {
        let result = upsert_account_for_reauth(fixture(workspace, user, org, "wrong"), &a.id);
        assert_eq!(
            result.err().as_deref(),
            Some("CODEX_OAUTH_RESTART_REQUIRED: CODEX_OAUTH_WORKSPACE_MISMATCH")
        );
        assert!(
            snapshot() == initial,
            "a rejected login changed the index or credentials"
        );
    }
    assert_eq!(
        upsert_account(fixture("B", "u", "org", "b2")).unwrap().id,
        b.id
    );
    assert_eq!(
        upsert_account_for_reauth(fixture("A", "u", "org", "a2"), &a.id)
            .unwrap()
            .id,
        a.id
    );
    let index = load_account_index();
    assert_eq!(index.accounts.len(), 2);
    assert_eq!(index.current_account_id.as_deref(), Some(b.id.as_str()));
    for (account, expected, generation) in [(&a, "A", "a2"), (&b, "B", "b2")] {
        let saved = load_account(&account.id).unwrap();
        assert_eq!(saved.account_id.as_deref(), Some(expected));
        assert_eq!(saved.account_name, account.account_name);
        assert_eq!(saved.tokens.refresh_token.as_deref(), Some(generation));
    }
    let renamed = upsert_account_for_reauth(
        fixture_with_email("renamed@example.invalid", "A", "u", "org", "a3"),
        &a.id,
    )
    .unwrap();
    assert_eq!(renamed.id, a.id);
    assert_eq!(renamed.email, "renamed@example.invalid");
    assert_eq!(load_account(&b.id).unwrap().email, b.email);
    assert_eq!(load_account_index().accounts.len(), 2);
}

#[test]
fn incomplete_workspace_metadata_allows_an_in_place_refresh_but_cannot_prove_a_duplicate() {
    let mut old = CodexAccount::new(
        "old".into(),
        "same@example.invalid".into(),
        fixture("A", "u", "org", "one"),
    );
    old.tokens.id_token.clear();
    old.tokens.access_token.clear();
    old.account_id = None;
    old.user_id = None;
    old.organization_id = None;
    let verify = |account: &CodexAccount, workspace, merging| {
        reauth_identity::verify(account, Some("u"), workspace, Some("org"), merging)
    };
    assert!(verify(&old, Some("A"), false).is_ok());
    assert!(verify(&old, Some("A"), true).is_err());
    old.account_id = Some("A".to_string());
    assert!(verify(&old, Some("B"), false).is_err());
    assert!(verify(&old, None, true).is_err());
    assert!(verify(&old, Some("A"), true).is_ok());
    old.tokens = fixture("B", "u", "org", "two");
    assert!(verify(&old, Some("A"), false).is_err());
}

#[tokio::test]
async fn pending_oauth_skips_quota_until_authorized() {
    use crate::modules::codex_quota;
    let Some(_) = crate::modules::account_storage_tests::isolated_data(concat!(
        module_path!(), "::pending_oauth_skips_quota_until_authorized"
    )) else { return };
    let email = "pending@example.invalid";
    let item = build_codex_batch_import_item(
        "test", 0, "test".into(),
        serde_json::json!({"type":"codex", "email":email, "authorization_status":"pending"}),
        true,
    ).await;
    assert_eq!(item.preview.quota_status, "skipped");
    assert!(item.preview.default_selected);

    let mut draft = create_pending_oauth_account(email.into(), Default::default()).unwrap();
    assert!(!codex_quota::supports_quota_refresh(&draft));
    let runtime = CodexQuotaRuntimeSnapshot::empty();
    let result = prepare_account_for_quota_query_with_runtime_snapshot(&draft.id, &runtime).await;
    assert_eq!(result.unwrap_err(), PENDING_OAUTH_QUOTA_ERROR);
    assert!(load_account(&draft.id).unwrap().quota_error.is_none());

    // Earlier versions persisted the failed pre-login quota check.
    codex_quota::write_quota_error(&mut draft, CODEX_MISSING_REFRESH_TOKEN_REAUTH_REASON.into());
    save_account(&draft).unwrap();
    let login = |generation| {
        upsert_account_for_reauth(fixture_with_email(email, "A", "u", "org", generation), &draft.id)
            .unwrap()
    };
    let mut saved = login("one");
    assert_eq!(saved.id, draft.id);
    assert!(codex_quota::supports_quota_refresh(&saved));
    assert!(load_account(&saved.id).unwrap().quota_error.is_none());

    codex_quota::write_quota_error(&mut saved, "429".into());
    save_account(&saved).unwrap();
    let renewed = login("two");
    assert!(renewed.token_generation > saved.token_generation);
    assert_eq!(renewed.quota_error.unwrap().message, "429");
}

#[test]
fn queued_login_keeps_the_selected_record_and_rejects_a_different_account() {
    let Some(_) = crate::modules::account_storage_tests::isolated_data(concat!(
        module_path!(), "::queued_login_keeps_the_selected_record_and_rejects_a_different_account"
    )) else { return };
    let email = "queued@example.invalid";
    let draft = create_pending_oauth_account(email.into(), Default::default()).unwrap();
    check_queued_login_target(&draft.id).unwrap();
    assert!(check_queued_login_target("../missing").is_err());
    assert!(check_queued_login_target("missing").is_err());
    let wrong = fixture_with_email("other@example.invalid", "A", "other", "org", "wrong");
    assert!(upsert_account_for_reauth(wrong, &draft.id).is_err());
    assert!(is_pending_oauth_account(&load_account(&draft.id).unwrap()));
    assert_eq!(load_account_index().accounts.len(), 1);
    let correct = fixture_with_email(email, "A", "u", "org", "correct");
    let saved = upsert_account_for_reauth(correct, &draft.id).unwrap();
    assert_eq!(saved.id, draft.id);
    let other_workspace = fixture_with_email(email, "B", "u", "org", "wrong");
    assert!(upsert_account_for_reauth(other_workspace, &draft.id).is_err());
    assert_eq!(load_account(&draft.id).unwrap().tokens.refresh_token.as_deref(), Some("correct"));
    assert_eq!(load_account_index().accounts.len(), 1);
}
