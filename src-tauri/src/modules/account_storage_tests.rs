//! Process-local configuration must never leak across the parallel test runner.
use super::codex_account;
use crate::models::codex::{CodexAccount, CodexTokens};
use std::path::PathBuf;

pub(crate) fn isolated_data(test_path: &str) -> Option<PathBuf> {
    isolated_root(test_path, false)
}

pub(crate) fn isolated_root(test_path: &str, default_location: bool) -> Option<PathBuf> {
    const CHILD: &str = "COCKPIT_ACCOUNT_STORAGE_TEST_CHILD";
    if let Some(dir) = std::env::var_os(CHILD) {
        let path = PathBuf::from(dir);
        assert_eq!(super::account::get_data_dir().unwrap(), path);
        return Some(path);
    }
    let temp = tempfile::tempdir().unwrap();
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    if default_location {
        cmd.env_remove("COCKPIT_TOOLS_PROFILE")
            .env_remove("COCKPIT_TOOLS_TEST_DATA_DIR")
            .env_remove("COCKPIT_TEST_DATA_DIR")
            .env_remove("COCKPIT_TOOLS_DATA_DIR")
            .env("XDG_DATA_HOME", temp.path().join(".local/share"))
            .env(CHILD, temp.path().join(super::data_paths::DATA_DIR));
    } else {
        cmd.env("COCKPIT_TOOLS_TEST_DATA_DIR", temp.path())
            .env("COCKPIT_TOOLS_DATA_DIR", temp.path())
            .env(CHILD, temp.path());
    }
    let output = cmd
        .args(["--exact", test_path.split_once("::").unwrap().1])
        .env("HOME", temp.path())
        .env("CODEX_HOME", temp.path().join("profile"))
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && out.contains("1 passed"),
        "{out}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    None
}

#[tokio::test]
async fn provider_audio_survives_export_import_but_not_unrelated_credentials() {
    use crate::models::codex::CodexApiProviderMode;
    let Some(_root) = isolated_data(concat!(
        module_path!(), "::provider_audio_survives_export_import_but_not_unrelated_credentials"
    )) else { return };
    let model = "gpt-6.3-astra";
    let save = |base: &str, audio| codex_account::upsert_api_key_account(
        "sk-fake-provider-audio".into(), Some(base.into()), Some(CodexApiProviderMode::Custom),
        None, None, vec![model.to_string()], Some(true), Some("responses".into()), false,
        false, [(model.to_string(), false)].into(), None, None, None, None, None, audio,
    ).unwrap();
    let base = "https://audio.example.invalid/v1";
    let account = save(base, Some([(" GPT-6.3-ASTRA ".to_string(), true)].into()));
    assert_eq!(account.api_model_audio_support.get(model), Some(&true));
    assert_eq!(account.api_model_vision_support.get(model), Some(&false));
    let exported = codex_account::export_accounts(std::slice::from_ref(&account.id)).unwrap();
    assert_eq!(exported.exported, 1);
    assert_eq!(save(base, None).api_model_audio_support.get(model), Some(&true));
    assert!(save(base, Some(Default::default())).api_model_audio_support.is_empty());
    let restored = codex_account::import_from_json(&exported.json).await.unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].api_model_audio_support.get(model), Some(&true));
    assert_eq!(codex_account::load_account(&account.id).unwrap().api_model_audio_support.get(model), Some(&true));
    assert!(save("https://different.example.invalid/v1", None).api_model_audio_support.is_empty());
}

#[test]
fn temporary_absence_preserves_current_account_and_reappearing_details() {
    let Some(root) = isolated_data(concat!(
        module_path!(),
        "::temporary_absence_preserves_current_account_and_reappearing_details"
    )) else {
        return;
    };
    let account = CodexAccount::new(
        "sample".into(),
        "sample@example.invalid".into(),
        CodexTokens {
            id_token: String::new(),
            access_token: "fixture".into(),
            refresh_token: None,
        },
    );
    codex_account::save_account(&account).unwrap();
    assert_eq!(codex_account::list_accounts_checked().unwrap().len(), 1);
    let mut index = codex_account::load_account_index();
    index.current_account_id = Some(account.id.clone());
    codex_account::save_account_index(&index).unwrap();
    let detail = root.join("codex_accounts/sample.json");
    let off = root.join("temporarily-offline");
    std::fs::rename(&detail, &off).unwrap();
    assert!(codex_account::list_accounts_checked().is_err());
    assert_eq!(
        codex_account::load_account_index()
            .current_account_id
            .as_deref(),
        Some("sample")
    );
    std::fs::rename(off, detail).unwrap();
    assert_eq!(
        codex_account::list_accounts_checked().unwrap()[0].id,
        "sample"
    );
    codex_account::remove_account("sample").unwrap();
    assert!(codex_account::list_accounts_checked().unwrap().is_empty());
    assert!(codex_account::load_account_index()
        .current_account_id
        .is_none());
}

#[test]
fn codex_pin_survives_delayed_background_saves_and_never_revives_a_deleted_account() {
    let Some(_) = isolated_data(concat!(
        module_path!(), "::codex_pin_survives_delayed_background_saves_and_never_revives_a_deleted_account"
    )) else { return };
    let id = "pin-sample";
    let before = CodexAccount::new(
        id.into(), "pin@example.invalid".into(),
        CodexTokens { id_token: String::new(), access_token: "fixture".into(), refresh_token: None },
    );
    codex_account::save_account(&before).unwrap();
    assert_eq!(codex_account::list_accounts_checked().unwrap().len(), 1);
    let pinned = codex_account::update_account_pinned(id, true).unwrap();
    assert!(pinned.pinned);
    assert_eq!(pinned.last_used, before.last_used);
    assert!(codex_account::save_account_preserving_egress_proxy(&before).unwrap().pinned);
    assert!(!codex_account::update_account_pinned(id, false).unwrap().pinned);
    assert!(!codex_account::save_account_preserving_egress_proxy(&pinned).unwrap().pinned);
    codex_account::remove_account(id).unwrap();
    assert!(codex_account::update_account_pinned(id, true).is_err());
    assert!(codex_account::load_account_checked(id).unwrap().is_none());
}

#[test]
fn codex_freeze_survives_delayed_background_saves_and_filters_ids() {
    let Some(_) = isolated_data(concat!(
        module_path!(), "::codex_freeze_survives_delayed_background_saves_and_filters_ids"
    )) else { return };
    let id = "freeze-sample";
    let before = CodexAccount::new(
        id.into(), "freeze@example.invalid".into(),
        CodexTokens { id_token: String::new(), access_token: "fixture".into(), refresh_token: None },
    );
    let other = CodexAccount::new(
        "active-sample".into(), "active@example.invalid".into(),
        CodexTokens { id_token: String::new(), access_token: "fixture-2".into(), refresh_token: None },
    );
    codex_account::save_account(&before).unwrap();
    codex_account::save_account(&other).unwrap();
    assert!(!codex_account::is_account_frozen(id));
    assert!(!codex_account::is_account_frozen("chatgpt_plan:grant-1"));

    let frozen = codex_account::update_account_frozen(id, true).unwrap();
    assert!(frozen.frozen);
    assert_eq!(frozen.last_used, before.last_used);
    assert!(codex_account::is_account_frozen(id));
    assert!(codex_account::save_account_preserving_egress_proxy(&before).unwrap().frozen);
    assert_eq!(
        codex_account::filter_unfrozen_account_ids(&[id.to_string(), other.id.clone()]),
        vec![other.id.clone()]
    );

    let unfrozen = codex_account::update_account_frozen(id, false).unwrap();
    assert!(!unfrozen.frozen);
    assert!(!codex_account::save_account_preserving_egress_proxy(&frozen).unwrap().frozen);
    assert_eq!(
        codex_account::filter_unfrozen_account_ids(&[id.to_string(), other.id.clone()]),
        vec![id.to_string(), other.id.clone()]
    );

    codex_account::remove_account(id).unwrap();
    assert!(codex_account::update_account_frozen(id, true).is_err());
    assert!(codex_account::load_account_checked(id).unwrap().is_none());
}

#[test]
fn codex_alias_backfill_preserves_edits_explicit_clears_and_deletions() {
    let Some(_) = isolated_data(concat!(
        module_path!(), "::codex_alias_backfill_preserves_edits_explicit_clears_and_deletions"
    )) else { return };
    let id = "alias-sample";
    let mut initial = CodexAccount::new(
        id.into(), "alias@example.invalid".into(),
        CodexTokens { id_token: String::new(), access_token: "fixture".into(), refresh_token: None },
    );
    initial.account_name = Some("Official".into());
    codex_account::save_account(&initial).unwrap();
    let write = |alias: &str, migration| codex_account::update_account_alias(id, alias, migration).unwrap();
    assert_eq!(write("  Local  ", true).as_deref(), Some("Local"));
    assert_eq!(write("New", false).as_deref(), Some("New"));
    assert_eq!(write("Stale", true).as_deref(), Some("New"));
    let merged = codex_account::save_account_preserving_egress_proxy(&initial).unwrap();
    assert_eq!(merged.account_name.as_deref(), Some("Official"));
    assert_eq!(merged.account_alias.as_deref(), Some("New"));
    assert_eq!(write(" ", false).as_deref(), Some(""));
    assert_eq!(write("Stale", true).as_deref(), Some(""));
    codex_account::remove_account(id).unwrap();
    assert!(write("Lost", true).is_none());
    assert!(codex_account::load_account_checked(id).unwrap().is_none());
}

#[test]
fn codex_freeze_blocks_auto_switch_source_and_target_and_restores_on_unfreeze() {
    let Some(_) = isolated_data(concat!(
        module_path!(), "::codex_freeze_blocks_auto_switch_source_and_target_and_restores_on_unfreeze"
    )) else { return };
    use crate::models::codex::{CodexAccountIndex, CodexAccountSummary, CodexQuota};

    let mut cfg = crate::modules::config::get_user_config();
    cfg.codex_auto_switch_enabled = true;
    cfg.codex_auto_switch_primary_threshold = 20;
    cfg.codex_auto_switch_secondary_threshold = 20;
    cfg.codex_auto_switch_account_scope_mode = "all_accounts".into();
    crate::modules::config::save_user_config(&cfg).unwrap();

    let make = |id: &str, hourly: i32| {
        let mut account = CodexAccount::new(
            id.into(), format!("{id}@example.invalid"),
            CodexTokens { id_token: String::new(), access_token: "fixture".into(), refresh_token: None },
        );
        account.quota = Some(
            serde_json::from_value::<CodexQuota>(serde_json::json!({
                "hourly_percentage": hourly,
                "hourly_reset_time": chrono::Utc::now().timestamp() + 3600,
                "hourly_window_minutes": 300,
                "hourly_window_present": true,
                "weekly_percentage": 80,
                "weekly_reset_time": chrono::Utc::now().timestamp() + 86400,
                "weekly_window_minutes": 10080,
                "weekly_window_present": true
            }))
            .unwrap(),
        );
        codex_account::save_account(&account).unwrap();
        CodexAccountSummary {
            id: account.id.clone(),
            email: account.email.clone(),
            plan_type: None,
            subscription_active_until: None,
            created_at: account.created_at,
            last_used: account.last_used,
        }
    };
    let mut index = CodexAccountIndex::default();
    index.accounts = vec![make("source", 10), make("target", 90)];
    index.current_account_id = Some("source".into());
    codex_account::save_account_index(&index).unwrap();

    // Baseline: unfrozen source below threshold picks unfrozen target.
    assert_eq!(
        codex_account::pick_auto_switch_target_if_needed().unwrap().map(|s| s.target_id),
        Some("target".into())
    );

    // Frozen source must not trigger auto-switch.
    codex_account::update_account_frozen("source", true).unwrap();
    assert_eq!(codex_account::pick_auto_switch_target_if_needed().unwrap(), None);
    assert!(codex_account::quota_switch_resets("source", chrono::Utc::now().timestamp()).is_empty());

    // Frozen target must not be selected as auto-switch target.
    codex_account::update_account_frozen("source", false).unwrap();
    codex_account::update_account_frozen("target", true).unwrap();
    assert_eq!(codex_account::pick_auto_switch_target_if_needed().unwrap(), None);
    let mut index = codex_account::load_account_index();
    index.current_account_id = Some("target".into());
    codex_account::save_account_index(&index).unwrap();
    assert!(!codex_account::quota_switch_target_allowed("source", "target"));

    // Unfreezing restores original auto-switch behavior.
    let mut index = codex_account::load_account_index();
    index.current_account_id = Some("source".into());
    codex_account::save_account_index(&index).unwrap();
    codex_account::update_account_frozen("target", false).unwrap();
    assert_eq!(
        codex_account::pick_auto_switch_target_if_needed().unwrap().map(|s| s.target_id),
        Some("target".into())
    );
}

#[test]
fn delayed_relay_results_only_change_the_same_credentials_quota() {
    let Some(_) = isolated_data(concat!(
        module_path!(),
        "::delayed_relay_results_only_change_the_same_credentials_quota"
    )) else {
        return;
    };
    let original = CodexAccount::new_api_key(
        "relay".into(),
        "relay@test.invalid".into(),
        "key-1".into(),
        crate::models::codex::CodexApiProviderMode::Custom,
        Some("https://relay.invalid".into()),
        None,
        None,
        vec![],
    );
    codex_account::save_account(&original).unwrap();
    let query = std::time::Instant::now();
    let quota = || {
        serde_json::from_value(serde_json::json!({
            "hourly_percentage":72, "weekly_percentage":17
        }))
        .unwrap()
    };
    codex_account::update_account_name("relay", "updated".into()).unwrap();
    codex_account::update_account_tags("relay", vec!["new".into()]).unwrap();
    let saved = codex_account::save_refreshed_quota(&original, quota(), None, query).unwrap();
    assert_eq!(saved.account_name.as_deref(), Some("updated"));
    assert_eq!(saved.tags.unwrap(), ["new"]);
    let late = std::time::Instant::now();
    codex_account::save_quota_sync_failure(
        &original,
        "new error".into(),
        std::time::Instant::now(),
    )
    .unwrap();
    assert!(codex_account::save_refreshed_quota(&original, quota(), None, late).is_err());
    let mut latest = codex_account::load_account("relay").unwrap();
    assert_eq!(latest.quota_error.as_ref().unwrap().message, "new error");
    assert_eq!(latest.tags.as_ref().unwrap(), &["new"]);
    latest.openai_api_key = Some("key-2".into());
    latest.token_generation += 1;
    codex_account::save_account(&latest).unwrap();
    let mut stale = original;
    stale.token_generation = latest.token_generation;
    codex_account::save_quota_sync_failure(&stale, "outdated".into(), std::time::Instant::now())
        .unwrap();
    assert!(
        codex_account::save_refreshed_quota(&stale, quota(), None, std::time::Instant::now())
            .is_err()
    );
    let current = codex_account::load_account("relay").unwrap();
    assert_eq!(current.quota_error.unwrap().message, "new error");
    assert_eq!(current.openai_api_key.as_deref(), Some("key-2"));
    assert_eq!(current.quota.unwrap().hourly_percentage, 72);
}

fn github_fixture(id: &str) -> serde_json::Value {
    serde_json::json!({
        "id":id, "github_login":id,"github_id": 1,"github_access_token":"fresh",
        "copilot_token":"stub","created_at":1,"last_used":2
    })
}

#[test]
fn a_concurrent_tag_edit_reads_credentials_after_the_detail_writer_releases_its_lock() {
    let Some(root) = isolated_data(concat!(
        module_path!(),
        "::a_concurrent_tag_edit_reads_credentials_after_the_detail_writer_releases_its_lock"
    )) else {
        return;
    };
    use super::github_copilot_account as github;
    let mut value = github_fixture("concurrent");
    github::import_from_json(&value.to_string()).unwrap();
    let detail = root.join("github_copilot_accounts/concurrent.json");
    let guard = super::account_file_crypto::lock_account_file_for_write(&detail).unwrap();
    value["github_access_token"] = "renewed".into();
    value["desktop_only"] = "kept".into();
    let encrypted =
        super::secure_account_storage::serialize_account_file("github_copilot", &value).unwrap();
    // Flush the staged file before racing the edit. A Windows disk flush can
    // outlast the entire foreground lock budget, unlike the final rename.
    let staged = root.join("renewed.json");
    super::atomic_write::write_secret_string_atomic(&staged, &encrypted).unwrap();
    let (tx, rx) = std::sync::mpsc::sync_channel(0);
    let worker = std::thread::spawn(move || {
        tx.send(()).unwrap();
        github::update_account_tags("concurrent", vec!["later".to_owned()])
    });
    rx.recv().unwrap();
    std::fs::rename(staged, &detail).unwrap();
    drop(guard);
    let saved = worker.join().unwrap().unwrap();
    assert_eq!(saved.github_access_token, "renewed");
    let contents = std::fs::read_to_string(&detail).unwrap();
    let (record, _) = super::secure_account_storage::deserialize_account_file::<serde_json::Value>(
        &detail, &contents,
    )
    .unwrap();
    assert_eq!(record["desktop_only"], "kept");
    assert_eq!(record["tags"], serde_json::json!(["later"]));
    assert_eq!(record["github_access_token"], "renewed");
}

#[test]
fn tags_cannot_recreate_deleted_index_entries() {
    let Some(root) = isolated_data(concat!(
        module_path!(),
        "::tags_cannot_recreate_deleted_index_entries"
    )) else {
        return;
    };
    use super::github_copilot_account as github;
    for id in ["keep", "gone"] {
        github::import_from_json(&github_fixture(id).to_string()).unwrap();
    }
    let detail = root.join("github_copilot_accounts/gone.json");
    let bytes = std::fs::read(&detail).unwrap();
    github::remove_account("gone").unwrap();
    std::fs::write(&detail, bytes).unwrap();
    assert!(github::update_account_tags("gone", vec!["stale".into()]).is_err());
    let kept = github::update_account_tags("keep", vec!["updated".into()]).unwrap();
    assert_eq!(kept.github_access_token, "fresh");
    assert_eq!(kept.last_used, 2);
    assert_eq!(github::list_accounts_checked().unwrap().len(), 1);
}

#[test]
fn batch_delete_validates_every_detail_before_committing_one_revision() {
    let Some(root) = isolated_data(concat!(
        module_path!(),
        "::batch_delete_validates_every_detail_before_committing_one_revision"
    )) else {
        return;
    };
    use super::github_copilot_account as github;
    use crate::models::github_copilot::GitHubCopilotAccountIndex;
    let store = super::provider_account_index::store::<GitHubCopilotAccountIndex>(
        &root.join("github_copilot_accounts.json"),
    )
    .unwrap();
    let ids = ["first", "second", "last"].map(String::from);
    for id in &ids {
        github::import_from_json(&github_fixture(id).to_string()).unwrap();
    }
    let rev = store.active_revision().unwrap().unwrap();
    let missing = root.join("github_copilot_accounts/second.json");
    let moved = root.join("offline");
    std::fs::rename(&missing, &moved).unwrap();
    std::fs::create_dir(&missing).unwrap();
    assert!(github::remove_accounts(&ids).is_err());
    std::fs::remove_dir(&missing).unwrap();
    std::fs::rename(moved, &missing).unwrap();
    assert_eq!(store.active_revision().unwrap(), Some(rev));
    assert_eq!(github::list_accounts_checked().unwrap().len(), 3);
    github::remove_accounts(&[
        "first".into(),
        "first".into(),
        "second".into(),
        "absent".into(),
    ])
    .unwrap();
    assert_eq!(store.active_revision().unwrap(), Some(rev + 1));
    assert_eq!(github::list_accounts_checked().unwrap().len(), 1);
    assert!(github::load_account("last").is_some());
    assert!(!missing.exists());
    assert!(github::load_account("first").is_none());
}

#[test]
fn partial_export_is_explicit_and_readable_items_round_trip() {
    let Some(_) = isolated_data(concat!(
        module_path!(),
        "::partial_export_is_explicit_and_readable_items_round_trip"
    )) else {
        return;
    };
    use super::github_copilot_account as github;
    github::import_from_json(&github_fixture("ok").to_string()).unwrap();
    let report = github::export_accounts(&["ok".into(), "absent".into(), "ok".into()]).unwrap();
    assert_eq!(report.requested_ids, ["ok", "absent"]);
    assert_eq!(report.failed_ids, ["absent"]);
    assert_eq!(report.exported, 1);
    github::remove_account("ok").unwrap();
    let restored = github::import_from_json(&report.json).unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].github_access_token, "fresh");
    assert!(report.response(false).is_err());
    let none = github::export_accounts(&["absent".into()]).unwrap();
    assert_eq!(none.exported, 0);
    assert_eq!(none.failed_ids, ["absent"]);
}

#[test]
fn zed_export_round_trip_keeps_version_current_account_and_private_details() {
    let Some(root) = isolated_data(concat!(
        module_path!(),
        "::zed_export_round_trip_keeps_version_current_account_and_private_details"
    )) else {
        return;
    };
    use super::zed_account as zed;
    let data = serde_json::json!({
        "version":"1.0","current_account_id":"visible",
        "accounts":[{"id":"visible","user_id":"1","github_login":"fixture","access_token":"temporary-token",
            "created_at":1,"last_used":2,"preferences_raw":{"numeric_id":9223372036854775807i64}}]
    });
    let imported = zed::import_from_json(&data.to_string()).unwrap();
    assert_eq!(imported.len(), 1);
    let detail = root.join("zed_accounts/visible.json");
    assert!(!std::fs::read_to_string(&detail)
        .unwrap()
        .contains("temporary-token"));
    let report = zed::export_accounts(&["missing".to_string(), "visible".to_string()]).unwrap();
    assert_eq!(report.exported_ids, ["visible"]);
    assert_eq!(report.failed_ids, ["missing"]);
    let backup: serde_json::Value = serde_json::from_str(&report.json).unwrap();
    assert_eq!(backup["version"], "1.0");
    assert_eq!(backup["current_account_id"], "visible");
    assert_eq!(
        backup["accounts"][0]["preferences_raw"]["numeric_id"],
        9223372036854775807i64
    );
    zed::remove_account("visible").unwrap();
    assert!(!detail.exists());
    let restored = zed::import_from_json(&report.json).unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(
        zed::resolve_current_account_id().as_deref(),
        Some("visible")
    );
    assert_eq!(
        zed::load_stored_account("visible").unwrap().access_token,
        "temporary-token"
    );
    assert!(zed::export_accounts(&[]).unwrap().response(false).is_ok());
}

#[test]
fn thousand_member_deletion_commits_once() {
    let Some(root) = isolated_data(concat!(
        module_path!(),
        "::thousand_member_deletion_commits_once"
    )) else {
        return;
    };
    use crate::models::github_copilot::{GitHubCopilotAccount, GitHubCopilotAccountIndex};
    let dir = root.join("github_copilot_accounts");
    std::fs::create_dir_all(&dir).unwrap();
    let store = super::provider_account_index::store::<GitHubCopilotAccountIndex>(
        &root.join("github_copilot_accounts.json"),
    )
    .unwrap();
    let mut index = GitHubCopilotAccountIndex::new();
    let mut ids = vec![];
    for i in 0..1000 {
        let id = format!("sample-{i}");
        let account: GitHubCopilotAccount = serde_json::from_value(github_fixture(&id)).unwrap();
        let sealed =
            super::secure_account_storage::serialize_account_file("github_copilot", &account)
                .unwrap();
        std::fs::write(dir.join(format!("{id}.json")), sealed).unwrap();
        index.accounts.push(account.summary());
        ids.push(id);
    }
    store.replace(&index).unwrap();
    let first = store.active_revision().unwrap().unwrap();
    let start = std::time::Instant::now();
    super::github_copilot_account::remove_accounts(&ids).unwrap();
    let duration = start.elapsed();
    println!("deleted 1000 encrypted fixtures in {duration:?}");
    assert_eq!(store.active_revision().unwrap(), Some(first + 1));
    assert!(super::github_copilot_account::list_accounts_checked()
        .unwrap()
        .is_empty());
    assert!(!dir.join(".pending-delete").exists());
    assert!(ids
        .iter()
        .all(|id| !dir.join(format!("{id}.json")).exists()));
}

#[tokio::test]
async fn import_proxy_precedes_first_oauth_save_and_excludes_web_sessions() {
    let Some(root) = isolated_data(concat!(
        module_path!(), "::import_proxy_precedes_first_oauth_save_and_excludes_web_sessions"
    )) else { return };
    let first = "http://127.0.0.1:3477/";
    let second = "http://127.0.0.1:3478/";
    let saved = codex_account::import_access_token_account(
        "fixture".into(), "at-opaque-fixture".into(), Some(first),
    ).unwrap();
    let read = |id: &str| codex_account::load_account(id).unwrap().egress_proxy_url;
    assert_eq!(read(&saved.id).as_deref(), Some(first));
    let imported = codex_account::import_from_json_with_proxy(
        r#"[{"access_token":"at-opaque-fixture"},{"accessToken":"at-web-fixture","user":{"email":"web@example.invalid"}}]"#,
        Some(second),
    ).await.unwrap();
    assert_eq!(imported.len(), 2);
    assert_eq!(imported[0].id, saved.id);
    assert_eq!(read(&saved.id).as_deref(), Some(second));
    assert!(imported[1].is_web_session_auth());
    assert!(read(&imported[1].id).is_none());

    // Importing without a new choice must not reset a pre-existing binding.
    codex_account::import_from_json("at-opaque-fixture").await.unwrap();
    assert_eq!(read(&saved.id).as_deref(), Some(second));

    let home = root.join("local-profile");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("auth.json"), r#"{"personal_access_token":"at-from-disk"}"#).unwrap();
    let local = codex_account::import_from_local_with_proxy(&home, Some(first)).unwrap();
    assert_ne!(local.id, saved.id);
    assert_eq!(read(&local.id).as_deref(), Some(first));
}
