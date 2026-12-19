//! Reopen the production account and group stores in fresh processes. No web
//! runtime, account service, or parent-process environment changes are needed.
use crate::modules::account_groups_store;
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const PHASE: &str = "COCKPIT_PASTE_STORAGE_CHILD_PHASE";
const EMAIL: &str = "Local-Test@example.invalid";
const ALIAS: &str = "local-test+alias@example.invalid";
const PASSWORD: &str = "fixture-only-密码---";
const EDITED: &str = "fixture-only-edited";
const FACTOR: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const OTHER_FACTOR: &str = "JBSWY3DPEHPK3PXP";
const COMPETING: &str = "competing@example.invalid";

fn race_email(phase: &str) -> &'static str {
    match phase {
        "race-a" => "competing-a@example.invalid",
        "race-b" => "competing-b@example.invalid",
        _ => panic!("unexpected race phase"),
    }
}

fn paste(email: &str, password: &str, factor: &str) -> Result<super::PastedLoginResult, String> {
    super::import_pasted_login(email.into(), password.into(), factor.into())
}

fn groups() -> account_groups_store::GroupStore {
    account_groups_store::store(account_groups_store::CODEX).unwrap()
}

fn verify_records(root: &Path, password: &str, factor: &str) {
    // Inspect the saved index before list_accounts_checked gets a chance to
    // repair it. A repair during the assertion would hide a failed commit.
    let index = super::read_saved_account_index().unwrap().unwrap();
    assert_eq!(index.accounts.len(), 2);
    let rows = super::list_accounts_checked().unwrap();
    assert_eq!(rows.len(), 2);
    let snapshot = groups().snapshot().unwrap();
    let stored: Value = serde_json::from_str(&snapshot.data).unwrap();
    for (email, expected_password, expected_factor) in [
        (EMAIL, password, factor),
        (ALIAS, "alias-fixture", OTHER_FACTOR),
    ] {
        let summary = index.accounts.iter().find(|s| s.email == email).unwrap();
        let record = rows.iter().find(|r| r.id == summary.id).unwrap();
        assert_eq!(record.email, email);
        assert!(super::is_pending_oauth_account(record));
        assert_eq!(record.account_password.as_deref(), Some(expected_password));
        assert_eq!(record.two_factor_secret.as_deref(), Some(expected_factor));
        if email == EMAIL {
            assert_eq!(stored[0]["accountIds"], json!([summary.id]));
            if password == EDITED {
                assert_eq!(record.account_note.as_deref(), Some("edited locally"));
            }
        }
        let path = root
            .join("codex_accounts")
            .join(format!("{}.json", summary.id));
        let raw = fs::read_to_string(path).unwrap();
        let envelope: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(envelope["kind"], "codex");
        assert!(envelope["ciphertext"]
            .as_str()
            .is_some_and(|s| !s.is_empty()));
        assert!(!raw.contains(expected_password) && !raw.contains(expected_factor));
    }
}

// Only the local claims decoder reads these values. No service, usable
// credential, or browser profile participates in the storage test.
fn local_claims(email: &str, user: &str, workspace: &str) -> super::CodexTokens {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    let claims = json!({
        "email": email,
        "https://api.openai.com/auth": {
            "chatgpt_user_id": user, "account_id": workspace, "organization_id": "local-org"
        }
    });
    super::CodexTokens {
        id_token: format!(
            "fixture.{}.unused",
            URL_SAFE_NO_PAD.encode(claims.to_string())
        ),
        access_token: "offline-fixture".into(),
        refresh_token: None,
    }
}

fn check_callback_storage(root: &Path, first_login: bool) {
    let index = super::read_saved_account_index().unwrap().unwrap();
    assert_eq!(index.accounts.len(), 2);
    let selected = index
        .accounts
        .iter()
        .find(|row| row.email == EMAIL)
        .unwrap();
    let alias = index
        .accounts
        .iter()
        .find(|row| row.email == ALIAS)
        .unwrap();
    let detail = |id: &str| root.join("codex_accounts").join(format!("{id}.json"));
    let selected_path = detail(&selected.id);
    let other_path = detail(&alias.id);
    let other_bytes = fs::read(&other_path).unwrap();
    let check_rejected = |id: &str, email: &str, user: &str, workspace: &str| {
        let before = fs::read(&selected_path).unwrap();
        let result =
            super::upsert_account_for_saved_login(local_claims(email, user, workspace), id, EMAIL);
        assert_eq!(
            result.err().as_deref(),
            Some("CODEX_OAUTH_RESTART_REQUIRED: CODEX_SAVED_LOGIN_CHANGED")
        );
        assert!(fs::read(&selected_path).unwrap() == before);
        assert!(fs::read(&other_path).unwrap() == other_bytes);
    };
    check_rejected(&selected.id, ALIAS, "user-a", "work-a");
    check_rejected(&alias.id, EMAIL, "user-a", "work-a");
    if first_login {
        let saved = super::upsert_account_for_saved_login(
            local_claims(EMAIL, "user-a", "work-a"),
            &selected.id,
            EMAIL,
        )
        .unwrap();
        assert_eq!(saved.id, selected.id);
    }
    check_rejected(&selected.id, EMAIL, "user-b", "work-a");
    check_rejected(&selected.id, EMAIL, "user-a", "work-b");
    let saved = super::read_pasted_login_target(&selected.id)
        .unwrap()
        .unwrap();
    assert!(!super::is_pending_oauth_account(&saved));
    assert_eq!(saved.email, EMAIL);
    assert_eq!(saved.account_id.as_deref(), Some("work-a"));
    assert_eq!(saved.user_id.as_deref(), Some("user-a"));
    assert_eq!(saved.account_password.as_deref(), Some(PASSWORD));
    assert_eq!(saved.two_factor_secret.as_deref(), Some(FACTOR));
    let bytes = fs::read_to_string(&selected_path).unwrap();
    assert!(
        !bytes.contains(PASSWORD) && !bytes.contains(FACTOR) && !bytes.contains("offline-fixture")
    );
    // Re-import the same batch immediately after authorization and again in
    // another process. A duplicate must not turn a connected account back into
    // a draft, update its last-used time, or replace its encrypted details.
    let prior_index = serde_json::to_value(super::read_saved_account_index().unwrap()).unwrap();
    let repeated = paste(
        &EMAIL.to_ascii_lowercase(),
        PASSWORD,
        &FACTOR.to_ascii_lowercase(),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(repeated).unwrap(),
        json!({ "id": selected.id, "email": EMAIL, "existing": true, "pending": false })
    );
    let other = paste(ALIAS, "alias-fixture", OTHER_FACTOR).unwrap();
    assert!(other.existing && other.pending && other.id == alias.id);
    let unindexed = super::save_pending_login_detail(
        EMAIL,
        &selected.id,
        false,
        super::CodexAccountNoteUpdate {
            account_password: Some(PASSWORD.into()),
            two_factor_secret: Some(FACTOR.into()),
            ..Default::default()
        },
        true,
        |_| panic!("must not republish an unindexed authorized record"),
    );
    assert_eq!(unindexed.err().as_deref(), Some("CODEX_PASTE_CONFLICT"));
    for (password, factor) in [(EDITED, FACTOR), (PASSWORD, OTHER_FACTOR)] {
        assert_eq!(
            paste(EMAIL, password, factor).err().as_deref(),
            Some("CODEX_PASTE_CONFLICT")
        );
    }
    assert_eq!(
        serde_json::to_value(super::read_saved_account_index().unwrap()).unwrap(),
        prior_index
    );
    assert!(fs::read_to_string(&selected_path).unwrap() == bytes);
    assert!(fs::read(&other_path).unwrap() == other_bytes);
    assert_eq!(super::collect_account_detail_file_ids().unwrap().len(), 2);
    let group: Value = serde_json::from_str(&groups().snapshot().unwrap().data).unwrap();
    assert_eq!(group[0]["accountIds"], json!([selected.id]));
}

fn run_phase(root: &Path, phase: &str) {
    // On Windows, overriding HOME alone does not redirect known folders.
    // Refuse to enter the migration or storage code unless both roots match.
    assert_eq!(
        super::get_old_codex_data_dir(),
        root.join("test-legacy-codex")
    );
    assert_eq!(crate::modules::account::resolve_data_dir().unwrap(), root);
    assert_eq!(crate::modules::account::get_data_dir().unwrap(), root);
    match phase {
        "insert" => {
            for (email, password, key) in [
                ("missing-domain", PASSWORD, FACTOR),
                ("test@empty..invalid", PASSWORD, FACTOR),
                (EMAIL, "example\tfixture", FACTOR),
                (EMAIL, " example", FACTOR),
                (EMAIL, PASSWORD, "123456"),
                (EMAIL, PASSWORD, "JBSWY3DPEHPK3PXPA"),
            ] {
                assert_eq!(
                    paste(email, password, key).err().as_deref(),
                    Some("CODEX_PASTE_INVALID")
                );
            }
            assert!(!root.join("codex_accounts.sqlite").exists());
            let first = paste(EMAIL, PASSWORD, FACTOR).unwrap();
            let response = serde_json::to_value(&first).unwrap();
            assert_eq!(
                response,
                json!({ "id": first.id, "email": EMAIL, "existing": false, "pending": true })
            );
            let alias = paste(ALIAS, "alias-fixture", OTHER_FACTOR).unwrap();
            assert!(!first.existing && !alias.existing);
            assert_eq!(first.email, EMAIL);
            assert_ne!(first.id, alias.id);
            let store = groups();
            let snapshot = store.snapshot().unwrap();
            let group = json!([{"id":"work","name":"Work","sortOrder":1,"accountIds":[first.id]}]);
            store
                .replace_json(&group.to_string(), Some(snapshot.revision))
                .unwrap();
            assert!(root.join("codex_accounts.sqlite").is_file());
            assert!(root.join("account_groups.sqlite").is_file());
        }
        "callback-save" => check_callback_storage(root, true),
        "callback-reopen" => check_callback_storage(root, false),
        "edit" => {
            verify_records(root, PASSWORD, FACTOR);
            let index = super::read_saved_account_index().unwrap().unwrap();
            let first = index.accounts.iter().find(|s| s.email == EMAIL).unwrap();
            let path = root
                .join("codex_accounts")
                .join(format!("{}.json", first.id));
            let original = fs::read(&path).unwrap();
            // Force the interleaving where a competing process has committed
            // its file after the initial lookup reported no record.
            let mut stale = super::read_pasted_login_target(&first.id).unwrap().unwrap();
            stale.account_password = Some("losing fixture".into());
            assert_eq!(
                super::create_pasted_login_detail(&mut stale)
                    .err()
                    .as_deref(),
                Some("CODEX_PASTE_CONFLICT")
            );
            assert!(fs::read(&path).unwrap() == original);
            let equivalent = FACTOR.to_ascii_lowercase().replacen("nbvg", "nb-v g", 1);
            let repeated = paste(&EMAIL.to_ascii_uppercase(), PASSWORD, &equivalent).unwrap();
            assert!(repeated.existing);
            assert_eq!(repeated.id, first.id);
            for (password, factor) in [(EDITED, FACTOR), (PASSWORD, OTHER_FACTOR)] {
                assert_eq!(
                    paste(EMAIL, password, factor).err().as_deref(),
                    Some("CODEX_PASTE_CONFLICT")
                );
            }
            assert!(
                fs::read(&path).unwrap() == original,
                "duplicate or conflict rewrote the detail"
            );
            // Separate edits must merge their own fields into the latest detail,
            // even when they begin together and target the same record.
            let updates = [
                super::CodexAccountNoteUpdate {
                    note: Some("edited locally".into()),
                    ..Default::default()
                },
                super::CodexAccountNoteUpdate {
                    account_password: Some(EDITED.into()),
                    ..Default::default()
                },
                super::CodexAccountNoteUpdate {
                    two_factor_secret: Some(OTHER_FACTOR.into()),
                    ..Default::default()
                },
            ];
            let start = std::sync::Barrier::new(updates.len());
            std::thread::scope(|scope| {
                for update in updates {
                    let start = &start;
                    scope.spawn(move || {
                        start.wait();
                        super::update_account_note(&first.id, update, None).unwrap();
                    });
                }
            });
            verify_records(root, EDITED, OTHER_FACTOR);
        }
        "interrupt" => {
            verify_records(root, EDITED, OTHER_FACTOR);
            // Reproduce a detail committed just before its summary write failed.
            let mut index = super::read_saved_account_index().unwrap().unwrap();
            index.accounts.retain(|s| s.email != EMAIL);
            super::save_account_index(&index).unwrap();
        }
        "retry" => {
            let index = super::read_saved_account_index().unwrap().unwrap();
            assert_eq!(index.accounts.len(), 1);
            assert_eq!(index.accounts[0].email, ALIAS);
            // An interrupted write must also be found when the retry changes
            // the spelling of the mailbox. A conflicting retry cannot replace it.
            assert_eq!(
                paste(&EMAIL.to_ascii_lowercase(), PASSWORD, FACTOR)
                    .err()
                    .as_deref(),
                Some("CODEX_PASTE_CONFLICT")
            );
            let restored = paste(&EMAIL.to_ascii_uppercase(), EDITED, OTHER_FACTOR).unwrap();
            assert!(restored.existing);
            assert_eq!(restored.email, EMAIL);
            let ids = super::collect_account_detail_file_ids().unwrap();
            assert_eq!(ids.len(), 2);
            assert!(ids.contains(&restored.id));
            assert!(ids.contains(&index.accounts[0].id));
            verify_records(root, EDITED, OTHER_FACTOR);
        }
        "damaged" => {
            let index = super::read_saved_account_index().unwrap().unwrap();
            let path = |email: &str| {
                let item = index.accounts.iter().find(|s| s.email == email).unwrap();
                root.join("codex_accounts")
                    .join(format!("{}.json", item.id))
            };
            let first = path(EMAIL);
            let original = fs::read(&first).unwrap();
            let mut envelope: Value = serde_json::from_slice(&original).unwrap();
            let mut ciphertext = envelope["ciphertext"].as_str().unwrap().to_owned();
            let replacement = if ciphertext.starts_with('A') {
                "B"
            } else {
                "A"
            };
            ciphertext.replace_range(0..1, replacement);
            envelope["ciphertext"] = json!(ciphertext);
            let modified = serde_json::to_string(&envelope).unwrap();
            assert!(
                crate::modules::secure_account_storage::deserialize_account_file::<Value>(
                    &first, &modified
                )
                .is_err()
            );

            // Never recreate an indexed record with a missing detail, overwrite
            // a partial write, or treat another account's valid file as a match.
            fs::remove_file(&first).unwrap();
            assert!(paste(EMAIL, EDITED, OTHER_FACTOR).is_err());
            assert!(!first.exists());
            for bad in [
                modified.into_bytes(),
                original[..original.len() / 2].to_vec(),
            ] {
                fs::write(&first, &bad).unwrap();
                assert!(paste(EMAIL, EDITED, OTHER_FACTOR).is_err());
                assert!(fs::read(&first).unwrap() == bad);
            }
            // Place a valid detail for ALIAS under the first account's filename.
            // Neither import nor editing may write to either record.
            let other = path(ALIAS);
            let untouched = fs::read(&other).unwrap();
            fs::write(&first, &untouched).unwrap();
            assert!(paste(EMAIL, EDITED, OTHER_FACTOR).is_err());
            assert!(fs::read(&first).unwrap() == untouched);
            let selected = index.accounts.iter().find(|s| s.email == EMAIL).unwrap();
            let result = super::update_account_note(
                &selected.id,
                super::CodexAccountNoteUpdate {
                    note: Some("wrong target".into()),
                    ..Default::default()
                },
                None,
            );
            assert!(
                fs::read(&other).unwrap() == untouched,
                "edited another account"
            );
            assert!(
                fs::read(&first).unwrap() == untouched,
                "replaced mismatched detail"
            );
            assert!(result.is_err());
            fs::write(first, original).unwrap();
            verify_records(root, EDITED, OTHER_FACTOR);
        }
        "reopen" => verify_records(root, EDITED, OTHER_FACTOR),
        "partial-update" => {
            let index = super::read_saved_account_index().unwrap().unwrap();
            let first = index.accounts.iter().find(|s| s.email == EMAIL).unwrap();
            let alias = index.accounts.iter().find(|s| s.email == ALIAS).unwrap();
            let other = root
                .join("codex_accounts")
                .join(format!("{}.json", alias.id));
            let untouched = fs::read(&other).unwrap();
            let check_saved = || {
                assert!(fs::read(&other).unwrap() == untouched, "edited the alias");
                let saved = super::read_saved_account_index().unwrap().unwrap();
                assert_eq!(saved.accounts.len(), 2);
                for original in [first, alias] {
                    assert!(saved
                        .accounts
                        .iter()
                        .any(|s| { s.id == original.id && s.email == original.email }));
                }
                let detail = super::read_pasted_login_target(&first.id).unwrap().unwrap();
                assert_eq!(detail.account_note.as_deref(), Some("note only"));
                detail
            };
            // An omitted field in a draft carries no instruction to clear it.
            let updated = super::create_pending_oauth_account(
                EMAIL.into(),
                super::CodexAccountNoteUpdate {
                    note: Some("note only".into()),
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(updated.id, first.id);
            let saved = check_saved();
            assert_eq!(saved.account_password.as_deref(), Some(EDITED));
            assert_eq!(saved.two_factor_secret.as_deref(), Some(OTHER_FACTOR));

            super::update_account_note(
                &first.id,
                super::CodexAccountNoteUpdate {
                    account_password: Some(String::new()),
                    two_factor_secret: Some(String::new()),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
            let cleared = check_saved();
            assert!(cleared.account_password.is_none());
            assert!(cleared.two_factor_secret.is_none());
        }
        "legacy" => {
            // A first launch may have encrypted details but no JSON index or
            // destination directory. Never replace a conflicting old record.
            let old = super::get_old_codex_data_dir().join("codex_accounts");
            fs::create_dir_all(&old).unwrap();
            let id = "codex_legacy_fixture";
            let mut record = super::CodexAccount::new(
                id.into(),
                EMAIL.into(),
                super::CodexTokens {
                    id_token: String::new(),
                    access_token: String::new(),
                    refresh_token: None,
                },
            );
            record.authorization_status = Some(super::CODEX_AUTHORIZATION_STATUS_PENDING.into());
            record.account_password = Some(PASSWORD.into());
            record.two_factor_secret = Some(FACTOR.into());
            let encrypted =
                crate::modules::secure_account_storage::serialize_account_file("codex", &record)
                    .unwrap();
            fs::write(old.join(format!("{id}.json")), &encrypted).unwrap();
            assert!(!root.join("codex_accounts").exists());
            assert_eq!(
                paste(EMAIL, EDITED, FACTOR).err().as_deref(),
                Some("CODEX_PASTE_CONFLICT")
            );
            let saved = paste(EMAIL, PASSWORD, FACTOR).unwrap();
            assert!(saved.existing);
            assert_eq!(saved.id, id);
            assert_eq!(
                super::read_saved_account_index()
                    .unwrap()
                    .unwrap()
                    .accounts
                    .len(),
                1
            );
            assert_eq!(super::collect_account_detail_file_ids().unwrap().len(), 1);
        }
        "race-a" | "race-b" => {
            let other = if phase == "race-a" {
                "race-b"
            } else {
                "race-a"
            };
            fs::write(root.join(phase), []).unwrap();
            let start = std::time::Instant::now();
            while !root.join(other).is_file() {
                assert!(
                    start.elapsed().as_secs() < 15,
                    "second writer did not start"
                );
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            match paste(race_email(phase), phase, FACTOR) {
                Ok(result) => assert!(!result.existing),
                Err(error) => panic!("distinct-email import unexpectedly failed: {error}"),
            }
            match paste(COMPETING, phase, FACTOR) {
                Ok(result) => {
                    assert!(!result.existing);
                    fs::write(root.join(format!("{phase}.saved")), []).unwrap();
                }
                Err(error) => assert_eq!(error, "CODEX_PASTE_CONFLICT"),
            }
        }
        "check-race" => {
            let index = super::read_saved_account_index().unwrap().unwrap();
            assert_eq!(index.accounts.len(), 5);
            let winners: Vec<_> = ["race-a", "race-b"]
                .into_iter()
                .filter(|phase| root.join(format!("{phase}.saved")).is_file())
                .collect();
            assert_eq!(winners.len(), 1);
            assert!(paste(COMPETING, winners[0], FACTOR).unwrap().existing);
            for phase in ["race-a", "race-b"] {
                let email = race_email(phase);
                let row = index
                    .accounts
                    .iter()
                    .find(|row| row.email == email)
                    .unwrap();
                let detail = super::read_pasted_login_target(&row.id).unwrap().unwrap();
                assert_eq!(detail.account_password.as_deref(), Some(phase));
                assert!(paste(email, phase, FACTOR).unwrap().existing);
            }
        }
        _ => panic!("unexpected storage test phase"),
    }
}

#[test]
fn pasted_logins_survive_restart_and_interrupted_index_write() {
    if let Ok(phase) = env::var(PHASE) {
        let root = PathBuf::from(env::var_os("COCKPIT_TOOLS_TEST_DATA_DIR").unwrap());
        assert!(root.is_absolute());
        assert_eq!(
            root.canonicalize().unwrap(),
            env::current_dir().unwrap().canonicalize().unwrap()
        );
        assert!(root.join(".paste-storage-test").is_file());
        run_phase(&root, &phase);
        return;
    }

    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    fs::write(root.join(".paste-storage-test"), b"local test").unwrap();
    let name = concat!(
        module_path!(),
        "::pasted_logins_survive_restart_and_interrupted_index_write"
    );
    let test = name.split_once("::").unwrap().1;
    let run_in = |root: &Path, phase: &str| {
        let mut child = Command::new(env::current_exe().unwrap());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            child.creation_flags(0x08000000);
        }
        let output = child
            .current_dir(root)
            .args(["--exact", test, "--test-threads=1"])
            .env(PHASE, phase)
            .env("COCKPIT_TOOLS_TEST_DATA_DIR", root)
            .env("COCKPIT_TEST_DATA_DIR", root)
            .env("COCKPIT_TOOLS_DATA_DIR", root)
            .env("CODEX_HOME", root.join("codex-home"))
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("LOCALAPPDATA", root)
            .env("APPDATA", root)
            .env("XDG_DATA_HOME", root)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{phase}: {stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    let callback = tempfile::tempdir().unwrap();
    fs::write(callback.path().join(".paste-storage-test"), b"local test").unwrap();
    for phase in ["insert", "callback-save", "callback-reopen"] {
        run_in(callback.path(), phase);
    }
    let legacy = tempfile::tempdir().unwrap();
    fs::write(legacy.path().join(".paste-storage-test"), b"local test").unwrap();
    run_in(legacy.path(), "legacy");
    let run = |phase: &str| run_in(root, phase);
    for phase in ["insert", "edit", "interrupt", "retry", "damaged", "reopen"] {
        run(phase);
    }
    run("partial-update");
    std::thread::scope(|scope| {
        scope.spawn(|| run("race-a"));
        scope.spawn(|| run("race-b"));
    });
    run("check-race");
}
