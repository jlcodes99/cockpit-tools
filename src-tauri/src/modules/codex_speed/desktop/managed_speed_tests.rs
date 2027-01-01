use super::*;
use rusqlite::Connection;
use serde_json::json;

fn owner() -> String {
    codex_account::desktop_renderer_owner_id("user-test", "workspace-test")
}

fn scope() -> String {
    ssh_server_identity::scoped_owner_atoms_key(&owner())
}

const MODEL: &str =
    r#"["workspace-test","user-test","user-test","chatgpt","local",null,"gpt-6.3-astra"]"#;

fn setup(config: &str) -> (tempfile::TempDir, Connection) {
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join(CONFIG_FILE),
        format!("service_tier='priority'\n{config}"),
    )
    .unwrap();
    let db = Connection::open(home.path().join(".codex-global-state.sqlite")).unwrap();
    db.execute_batch(
        "PRAGMA user_version=1;
         CREATE TABLE settings(scope TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL,
             PRIMARY KEY(scope, key)) WITHOUT ROWID;",
    )
    .unwrap();
    (home, db)
}

fn put(db: &Connection, scope: &str, key: &str, raw: &str) {
    db.execute(
        "INSERT OR REPLACE INTO settings VALUES (?1, ?2, ?3)",
        (scope, key, raw),
    )
    .unwrap();
}

fn get(db: &Connection, scope: &str, key: &str) -> String {
    db.query_row(
        "SELECT value FROM settings WHERE scope=?1 AND key=?2",
        (scope, key),
        |r| r.get(0),
    )
    .unwrap()
}

fn sync(home: &Path, speed: CodexAppSpeed) -> Result<(), &'static str> {
    sync_saved_speed(home, &owner(), "workspace-test", "user-test", &speed)
}

#[test]
fn fast_launch_updates_only_the_matching_saved_speed() {
    let (home, db) = setup("model = 'gpt-6.3-astra'\nmodel_provider = 'openai'\n");
    let mut saved = json!({(MODEL):"default"});
    for (from, to) in [
        ("workspace-test", "another"),
        ("user-test", "another"),
        ("local", "remote"),
        ("chatgpt", "other"),
        ("gpt-6.3-astra", "other"),
        ("null", "\"work\""),
    ] {
        saved[MODEL.replace(from, to)] = json!("default");
    }
    let raw = saved.to_string();
    put(&db, &scope(), SPEEDS, &raw);
    put(&db, "electron-owner-atoms:another", SPEEDS, &raw);
    write_app_speed_for_launch(home.path(), CodexAppSpeed::Fast, true).unwrap();
    sync_saved_speed(
        home.path(),
        "another",
        "workspace-test",
        "user-test",
        &CodexAppSpeed::Fast,
    )
    .unwrap();
    assert_eq!(get(&db, "electron-owner-atoms:another", SPEEDS), raw);
    put(&db, &scope(), "other", &raw);
    assert_eq!(get(&db, &scope(), SPEEDS), raw);
    sync(home.path(), CodexAppSpeed::Fast).unwrap();
    saved.as_object_mut().unwrap().remove(MODEL);
    assert_eq!(
        serde_json::from_str::<Value>(&get(&db, &scope(), SPEEDS)).unwrap(),
        saved
    );
    assert_eq!(get(&db, "electron-owner-atoms:another", SPEEDS), raw);
    assert_eq!(get(&db, &scope(), "other"), raw);
    db.execute_batch("CREATE TRIGGER no_rewrite BEFORE UPDATE ON settings BEGIN SELECT RAISE(ABORT, 'unexpected write'); END;").unwrap();
    sync(home.path(), CodexAppSpeed::Fast).unwrap();
}

#[test]
fn named_profile_uses_its_model_and_keeps_the_unprofiled_choice() {
    let (home, db) =
        setup("profile = 'work'\nmodel = 'fallback'\n[profiles.work]\nmodel = 'gpt-6.3-astra'\n");
    let named = MODEL.replace("null", "\"work\"");
    let saved = json!({(MODEL):"priority", (named.clone()):"default"});
    put(&db, &scope(), SPEEDS, &saved.to_string());
    sync(home.path(), CodexAppSpeed::Standard).unwrap();
    assert_eq!(get(&db, &scope(), SPEEDS), saved.to_string());
    write_app_speed_for_launch(home.path(), CodexAppSpeed::Ultrafast, true).unwrap();
    sync(home.path(), CodexAppSpeed::Ultrafast).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&get(&db, &scope(), SPEEDS)).unwrap(),
        json!({(MODEL):"priority"})
    );
}

#[test]
fn keeps_manual_acceleration_and_unrecognized_values() {
    let (home, db) = setup("model='gpt-6.3-astra'");
    for value in ["priority", "ultrafast", "future"] {
        let raw = json!({(MODEL):value}).to_string();
        put(&db, &scope(), SPEEDS, &raw);
        sync(home.path(), CodexAppSpeed::Fast).unwrap();
        sync(home.path(), CodexAppSpeed::Standard).unwrap();
        assert_eq!(get(&db, &scope(), SPEEDS), raw);
    }
}

#[test]
fn never_creates_a_store_or_preference_or_guesses_the_model() {
    let home = tempfile::tempdir().unwrap();
    write_app_speed_for_launch(home.path(), CodexAppSpeed::Fast, false).unwrap();
    fs::write(
        home.path().join(CONFIG_FILE),
        "model='gpt-6.3-astra'\nservice_tier='priority'",
    )
    .unwrap();
    sync(home.path(), CodexAppSpeed::Fast).unwrap();
    assert!(!home.path().join(".codex-global-state.sqlite").exists());
    let (dir, db) = setup("model='gpt-6.3-astra'");
    sync(dir.path(), CodexAppSpeed::Fast).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM settings", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    put(&db, &scope(), SPEEDS, "{ }");
    sync(dir.path(), CodexAppSpeed::Fast).unwrap();
    assert_eq!(get(&db, &scope(), SPEEDS), "{ }");
    let raw = json!({(MODEL):"default"}).to_string();
    put(&db, &scope(), SPEEDS, &raw);
    for config in [
        "service_tier='priority'",
        "model='gpt-6.3-astra'\nservice_tier='default'",
        "model='gpt-6.3-astra'\nservice_tier='priority'\nmodel_provider='other'",
        "model='gpt-6.3-astra'\nservice_tier='priority'\nopenai_base_url='http://localhost'",
    ] {
        fs::write(dir.path().join(CONFIG_FILE), config).unwrap();
        sync(dir.path(), CodexAppSpeed::Fast).unwrap();
        assert_eq!(get(&db, &scope(), SPEEDS), raw);
    }
}

#[test]
fn leaves_busy_unknown_and_malformed_stores_intact() {
    let (home, db) = setup("model='gpt-6.3-astra'");
    for raw in ["not json", "[]"] {
        put(&db, &scope(), SPEEDS, raw);
        assert!(sync(home.path(), CodexAppSpeed::Fast).is_err());
        assert_eq!(get(&db, &scope(), SPEEDS), raw);
    }
    let raw = json!({(MODEL):"default"}).to_string();
    put(&db, &scope(), SPEEDS, &raw);
    db.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(sync(home.path(), CodexAppSpeed::Fast).is_err());
    db.execute_batch("ROLLBACK; PRAGMA user_version=99")
        .unwrap();
    assert!(sync(home.path(), CodexAppSpeed::Fast).is_err());
    assert_eq!(get(&db, &scope(), SPEEDS), raw);
}
