use super::*;

fn fixture(workspace: &str, user: &str, org: &str, generation: &str) -> CodexTokens {
    fixture_with_email("same@example.invalid", workspace, user, org, generation)
}

fn fixture_with_email(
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
