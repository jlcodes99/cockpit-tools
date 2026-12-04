use super::*;
use crate::models::TokenData;

const AUTH_SYNC: &str =
    r#"secret://{"extensionId":"google.google-antigravity","key":"antigravity.authSync"}"#;
const USER_STATUS: &str = "antigravityUnifiedStateSync.userStatus";
const OAUTH: &str = "antigravityUnifiedStateSync.oauthToken";
const OTHER_SECRET: &str =
    r#"secret://{"extensionId":"google.google-antigravity","key":"unrelated"}"#;
const AUTH_CONTEXT: &str = "authStateWithContextSentinelKey";

fn account(name: &str) -> Account {
    let email = format!("{name}@example.com");
    let token = TokenData::new(
        format!("access-{name}"),
        format!("refresh-{name}"),
        3600,
        Some(email.clone()),
        None,
        None,
    );
    Account::new(name.to_string(), email, token)
}

fn profile() -> (tempfile::TempDir, PathBuf, Connection) {
    let dir = tempfile::Builder::new()
        .prefix("Antigravity IDE ")
        .tempdir()
        .unwrap();
    let global_storage = dir.path().join("User").join("globalStorage");
    std::fs::create_dir_all(&global_storage).unwrap();
    let db_path = global_storage.join("state.vscdb");
    let conn = Connection::open(&db_path).unwrap();
    conn.execute(
        "CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value BLOB)",
        [],
    )
    .unwrap();
    (dir, db_path, conn)
}

fn set(conn: &Connection, key: &str, value: &str) {
    conn.execute(
        "INSERT OR REPLACE INTO ItemTable VALUES (?, ?)",
        [key, value],
    )
    .unwrap();
}

fn get(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM ItemTable WHERE key = ?", [key], |row| {
        row.get(0)
    })
    .optional()
    .unwrap()
}

#[test]
fn ide_profile_switch_replaces_oauth_and_status_and_clears_stale_auth_sync() {
    let (dir, db_path, conn) = profile();
    let mut previous = account("previous");
    previous.token.project_id = Some("previous-project".to_string());
    let next = account("next");
    inject_account_token_to_path(&db_path, &previous).unwrap();
    set(
        &conn,
        AUTH_SYNC,
        r#"{"signedIn":true,"email":"previous@example.com","isGcpTos":false,"ts":1}"#,
    );
    set(&conn, OTHER_SECRET, "keep me");
    let mut old_oauth = decode_topic(&conn, OAUTH);
    old_oauth.extend(protobuf::create_unified_topic_entry(
        AUTH_CONTEXT,
        b"old auth state",
    ));
    old_oauth.extend(protobuf::create_unified_topic_entry(
        "unrelated",
        b"unrelated state",
    ));
    set(&conn, OAUTH, &general_purpose::STANDARD.encode(old_oauth));

    crate::modules::instance::inject_account_to_profile_with_account(dir.path(), &next).unwrap();

    assert_eq!(get(&conn, AUTH_SYNC), None);
    assert_eq!(get(&conn, OTHER_SECRET).as_deref(), Some("keep me"));
    assert_eq!(
        get(&conn, "antigravityUnifiedStateSync.enterprisePreferences"),
        None
    );
    assert_eq!(
        protobuf::extract_email_from_unified_user_status(&decode_topic(&conn, USER_STATUS)),
        Some(next.email)
    );
    let oauth = decode_topic(&conn, OAUTH);
    assert_eq!(
        protobuf::extract_refresh_token_from_unified_oauth_token(&oauth),
        Some(next.token.refresh_token)
    );
    assert_eq!(
        protobuf::remove_unified_topic_entry(&oauth, AUTH_CONTEXT).unwrap(),
        oauth
    );
    assert_ne!(
        protobuf::remove_unified_topic_entry(&oauth, "unrelated").unwrap(),
        oauth
    );
}

fn decode_topic(conn: &Connection, key: &str) -> Vec<u8> {
    general_purpose::STANDARD
        .decode(get(conn, key).unwrap())
        .unwrap()
}

#[test]
fn repeated_ide_injection_preserves_matching_status_caches() {
    let (dir, _, conn) = profile();
    let next = account("next");
    let marker = r#"{"signedIn":true,"email":"Next@example.com","isGcpTos":false,"ts":1}"#;
    let mut cached_status = protobuf::create_unified_topic_entry(
        "userStatusSentinelKey",
        &protobuf::create_minimal_user_status_payload(&next.email),
    );
    cached_status.extend(protobuf::create_unified_topic_entry(
        "cachedModels",
        b"cached models",
    ));
    let cached_status = general_purpose::STANDARD.encode(cached_status);
    set(&conn, AUTH_SYNC, marker);
    set(&conn, USER_STATUS, &cached_status);

    for _ in 0..2 {
        crate::modules::instance::inject_account_to_profile_with_account(dir.path(), &next)
            .unwrap();
        assert_eq!(get(&conn, AUTH_SYNC).as_deref(), Some(marker));
        assert_eq!(
            get(&conn, USER_STATUS).as_deref(),
            Some(cached_status.as_str())
        );
    }
}

#[test]
fn ide_injection_repairs_unreadable_status_even_after_older_switch_wrote_target_oauth() {
    let (dir, db_path, conn) = profile();
    let next = account("next");
    inject_account_token_to_path(&db_path, &next).unwrap();
    set(&conn, AUTH_SYNC, "opaque stale ciphertext");
    set(&conn, USER_STATUS, "unknown owner");

    crate::modules::instance::inject_account_to_profile_with_account(dir.path(), &next).unwrap();

    assert_eq!(get(&conn, AUTH_SYNC), None);
    assert_eq!(
        protobuf::extract_email_from_unified_user_status(&decode_topic(&conn, USER_STATUS)),
        Some(next.email)
    );
}

#[test]
fn antigravity_shared_switch_updates_profile_and_credentials_together() {
    let (dir, db_path, conn) = profile();
    let previous = account("previous");
    let next = account("next");
    inject_account_token_to_path(&db_path, &previous).unwrap();
    set(&conn, AUTH_SYNC, "opaque stale ciphertext");
    let old_oauth = get(&conn, OAUTH);
    let old_status = get(&conn, USER_STATUS);
    let result = crate::modules::antigravity_shared_switch::sync_ide_profile(
        Some(dir.path()),
        &next,
        || Err("test credential write failed".to_string()),
    );
    assert_eq!(result, Err("test credential write failed".to_string()));
    assert_eq!(get(&conn, OAUTH), old_oauth);
    assert_eq!(get(&conn, USER_STATUS), old_status);
    assert_eq!(
        get(&conn, AUTH_SYNC).as_deref(),
        Some("opaque stale ciphertext")
    );

    let wrote_credential = std::cell::Cell::new(false);
    crate::modules::antigravity_shared_switch::sync_ide_profile(Some(dir.path()), &next, || {
        assert_eq!(get(&conn, OAUTH), old_oauth);
        wrote_credential.set(true);
        Ok(())
    })
    .unwrap();
    assert!(wrote_credential.get());
    assert_eq!(get(&conn, AUTH_SYNC), None);
    assert_eq!(
        protobuf::extract_refresh_token_from_unified_oauth_token(&decode_topic(&conn, OAUTH)),
        Some(next.token.refresh_token)
    );
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap();
    assert_eq!(integrity, "ok");
}

#[test]
fn failed_sqlite_write_rolls_back_auth_sync_and_skips_system_credentials() {
    let (dir, db_path, conn) = profile();
    let previous = account("previous");
    inject_account_token_to_path(&db_path, &previous).unwrap();
    set(&conn, AUTH_SYNC, "opaque stale ciphertext");
    let old_oauth = get(&conn, OAUTH);
    conn.execute_batch(
        "CREATE TRIGGER reject_onboarding BEFORE INSERT ON ItemTable
         WHEN new.key = 'antigravityOnboarding'
         BEGIN SELECT RAISE(ABORT, 'test database write failed'); END;",
    )
    .unwrap();

    let result = inject_ide_account_to_profile(dir.path(), &account("next"), || {
        panic!("DB failure must prevent writes to the credential store")
    });
    assert!(result.unwrap_err().contains("test database write failed"));
    assert_eq!(
        get(&conn, AUTH_SYNC).as_deref(),
        Some("opaque stale ciphertext")
    );
    assert_eq!(get(&conn, OAUTH), old_oauth);
}

#[test]
fn shared_ide_can_seed_a_fresh_profile_without_copying_desktop_state() {
    let dir = tempfile::tempdir().unwrap();
    let desktop = dir.path().join("Antigravity");
    let ide = dir.path().join("Antigravity IDE");
    let next = account("next");
    crate::modules::antigravity_shared_switch::sync_ide_profile(Some(&ide), &next, || Ok(()))
        .unwrap();

    let conn = Connection::open_with_flags(
        antigravity_paths::profile_state_db(&ide),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    assert!(!desktop.exists());
    assert_eq!(get(&conn, AUTH_SYNC), None);
    assert_eq!(
        protobuf::extract_refresh_token_from_unified_oauth_token(&decode_topic(&conn, OAUTH)),
        Some(next.token.refresh_token)
    );
}

#[cfg(unix)]
#[test]
fn ide_profile_switch_updates_a_linked_database_in_place() {
    let (_source, db_path, conn) = profile();
    let linked = tempfile::tempdir().unwrap();
    let linked_db = antigravity_paths::profile_state_db(linked.path());
    std::fs::create_dir_all(linked_db.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&db_path, &linked_db).unwrap();
    set(&conn, AUTH_SYNC, "opaque stale ciphertext");

    inject_ide_account_to_profile(linked.path(), &account("next"), || Ok(())).unwrap();

    assert!(linked_db
        .symlink_metadata()
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(get(&conn, AUTH_SYNC), None);
}
