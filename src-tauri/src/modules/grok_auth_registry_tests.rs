use super::*;
use serde_json::json;

fn registry() -> Value {
    json!({
        (grok_oauth::AUTH_REGISTRY_KEY): {
            "key": "legacy-session", "user_id": "xai-user", "email": "same@example.invalid",
            "refresh_token": "xai-refresh", "auth_mode": "oidc"
        },
        "cursor::session": {
            "key": "current-session", "user_id": "cursor-user", "email": "same@example.invalid",
            "auth_mode": "oidc", "create_time": "2026-12-25T01:00:00Z",
            "other_fields": {"managed_by_cli": true}
        },
        "another::scope": { "other": true }
    })
}

#[test]
fn unified_cli_import_and_current_account_choose_the_same_session() {
    let data = registry();
    let legacy = account_from_auth_object(&data[grok_oauth::AUTH_REGISTRY_KEY]).unwrap();
    let cursor = parse_auth_registry(&data).unwrap();
    assert_eq!(cursor.user_id.as_deref(), Some("cursor-user"));
    assert_eq!(cursor.auth_mode.as_str(), "cursor");
    assert!(cursor.token_endpoint.is_none());
    assert!(!accounts_match_for_upsert(&cursor, &legacy));
    assert!(resolve_account_id_from_registry(std::slice::from_ref(&legacy), &data).is_none());
    let id = cursor.id.clone();
    assert_eq!(
        resolve_account_id_from_registry(&[legacy, cursor], &data),
        Some(id)
    );
}

#[test]
fn malformed_cursor_session_never_relabels_a_previous_xai_login() {
    let mut data = registry();
    let legacy = account_from_auth_object(&data[grok_oauth::AUTH_REGISTRY_KEY]).unwrap();
    for invalid in [
        Value::Null,
        json!({"email": "same@example.invalid"}),
        json!({"key": " "}),
    ] {
        data["cursor::session"] = invalid;
        assert!(parse_auth_registry(&data).is_err());
        assert!(resolve_account_id_from_registry(std::slice::from_ref(&legacy), &data).is_none());
    }
    data.as_object_mut().unwrap().remove("cursor::session");
    assert_eq!(parse_auth_registry(&data).unwrap().user_id, legacy.user_id);
}

#[test]
fn switching_a_cursor_session_preserves_its_format_and_sibling_scopes() {
    let data = registry();
    let mut other = data.clone();
    other["cursor::session"]["key"] = json!("another-session");
    other["cursor::session"]["user_id"] = json!("another-user");
    let account = parse_auth_registry(&other).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let auth = dir.path().join(AUTH_FILE);
    fs::write(&auth, data.to_string()).unwrap();
    write_account_to_profile(&account, dir.path()).unwrap();
    assert_eq!(read_auth_registry(&auth).unwrap().unwrap(), other);
    assert!(remove_matching_auth_scope(&auth, &account, false).unwrap());
    other.as_object_mut().unwrap().remove("cursor::session");
    assert_eq!(read_auth_registry(&auth).unwrap().unwrap(), other);
}

#[test]
fn matching_bearer_or_email_does_not_cross_grok_login_scopes() {
    let mut data = registry();
    data["cursor::session"] = data[grok_oauth::AUTH_REGISTRY_KEY].clone();
    let legacy = account_from_auth_object(&data[grok_oauth::AUTH_REGISTRY_KEY]).unwrap();
    let cursor = parse_auth_registry(&data).unwrap();
    assert!(!accounts_match_for_upsert(&cursor, &legacy));
    assert_eq!(
        resolve_account_id_from_registry(&[legacy.clone(), cursor.clone()], &data),
        Some(cursor.id.clone())
    );
    let legacy_only = auth_registry_for(&legacy, None);
    assert!(find_matching_auth_entry_in_registry(&legacy_only, &cursor).is_none());
    let cursor_only = auth_registry_for(&cursor, None);
    assert!(find_matching_auth_entry_in_registry(&cursor_only, &legacy).is_none());
}

#[test]
fn an_explicit_legacy_install_uses_xai_without_modifying_the_shared_registry() {
    let dir = tempfile::tempdir().unwrap();
    let auth = dir.path().join(AUTH_FILE);
    let original = registry();
    fs::write(&auth, original.to_string()).unwrap();
    for (channel, expected) in [
        ("", GrokAuthMode::Oauth),
        ("channel = \"alpha\"", GrokAuthMode::Oauth),
        ("channel = \"unified\"", GrokAuthMode::Cursor),
        ("channel = \"unified-alpha\"", GrokAuthMode::Cursor),
    ] {
        fs::write(
            dir.path().join(CONFIG_FILE),
            format!("[cli]\ninstaller = \"internal\"\n{channel}\n"),
        )
        .unwrap();
        let selected = local_registry_view(&auth, read_auth_registry(&auth).unwrap().unwrap());
        assert_eq!(parse_auth_registry(&selected).unwrap().auth_mode, expected);
        assert_eq!(read_auth_registry(&auth).unwrap().unwrap(), original);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn cursor_import_switch_export_and_local_refresh_use_the_unified_slot_only() {
    let Some(root) = crate::modules::account_storage_tests::isolated_data(concat!(
        module_path!(),
        "::cursor_import_switch_export_and_local_refresh_use_the_unified_slot_only"
    )) else {
        return;
    };
    let home = default_grok_home().unwrap();
    assert_eq!(home, root.join(".grok"));
    fs::create_dir_all(&home).unwrap();
    let path = home.join(AUTH_FILE);
    let mut source = registry();
    let mut legacy_only = source.clone();
    legacy_only.as_object_mut().unwrap().remove(CURSOR_SESSION);
    let legacy = import_from_json(&legacy_only.to_string())
        .unwrap()
        .remove(0);
    fs::write(&path, source.to_string()).unwrap();
    let new = import_from_local().unwrap().remove(0);
    assert_ne!(new.id, legacy.id);
    assert_eq!(new.auth_mode, GrokAuthMode::Cursor);
    assert!(new.access_token.is_empty());
    assert_eq!(
        reconcile_current_account_id().unwrap().as_deref(),
        Some(new.id.as_str())
    );
    assert_eq!(list_accounts_checked().unwrap().len(), 2);

    // Reimport a newer record without carrying over the previous session's fields.
    source[CURSOR_SESSION]["key"] = json!("rotated");
    source[CURSOR_SESSION]
        .as_object_mut()
        .unwrap()
        .remove("other_fields");
    fs::write(&path, source.to_string()).unwrap();
    assert_eq!(import_from_local().unwrap()[0].id, new.id);
    let exported = export_accounts(std::slice::from_ref(&new.id)).unwrap();
    assert_eq!(import_from_json(&exported.json).unwrap()[0].id, new.id);
    let current = prepare_account_for_injection(&new.id).await.unwrap();
    assert_eq!(current.auth_raw.as_ref().unwrap(), &source[CURSOR_SESSION]);
    assert!(current.refresh_token.is_none());
    assert!(crate::modules::opencode_auth::replace_xai_entry_from_grok(&current).is_err());
    fs::write(&path, legacy_only.to_string()).unwrap();
    inject_to_default(&new.id).unwrap();
    assert_eq!(read_auth_registry(&path).unwrap().unwrap(), source);
    let (_, isolated) = prepare_account_home(&new.id).unwrap();
    assert_eq!(
        read_auth_registry(&isolated.join(AUTH_FILE))
            .unwrap()
            .unwrap(),
        json!({
            (CURSOR_SESSION): source[CURSOR_SESSION]
        })
    );
    assert_eq!(
        load_account(&legacy.id).unwrap().access_token,
        "legacy-session"
    );
}
