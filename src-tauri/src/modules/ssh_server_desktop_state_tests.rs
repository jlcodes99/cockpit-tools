use super::*;
use rusqlite::OptionalExtension;
use serde_json::json;

const SECTIONS: &str = "sidebar-custom-sections-v3";
const A: &str = "remote-ssh-discovered:a";
const B: &str = "remote-ssh-discovered:b";

fn put(db: &Connection, scope: &str, key: &str, value: Value) {
    db.execute(
        "INSERT OR REPLACE INTO settings VALUES (?1, ?2, ?3)",
        (scope, key, value.to_string()),
    )
    .unwrap();
}

fn get(db: &Connection, scope: &str, key: &str) -> Option<Value> {
    let raw: Option<String> = db
        .query_row(
            "SELECT value FROM settings WHERE scope=?1 AND key=?2",
            (scope, key),
            |row| row.get(0),
        )
        .optional()
        .unwrap();
    raw.map(|s| serde_json::from_str(&s).unwrap())
}

fn profile(owner: &str) -> (tempfile::TempDir, Connection) {
    let home = tempfile::tempdir().unwrap();
    let db = Connection::open(home.path().join(DATABASE)).unwrap();
    db.execute_batch("PRAGMA user_version=1;
        CREATE TABLE settings(scope TEXT, key TEXT, value TEXT, PRIMARY KEY(scope,key)) WITHOUT ROWID;").unwrap();
    put(&db, "global", identity::RENDERER_OWNER, json!(owner));
    put(
        &db,
        "global",
        identity::CONNECTIONS,
        json!([
            {"hostId":A, "alias":"a"}, {"hostId":B, "alias":"b"},
            {"hostId":"remote-ssh-discovered:unused", "alias":"unused"}
        ]),
    );
    put(
        &db,
        "global",
        "remote-projects",
        json!([
            {"id":"one", "hostId":A, "remotePath":"/work"},
            {"id":"two", "hostId":B, "remotePath":"/work"},
            {"id":"cloud", "hostId":"cloud", "remotePath":"/cloud"}
        ]),
    );
    (home, db)
}

fn startup(home: &Path, next: &str) -> (Value, bool) {
    prepare_sqlite_startup(home, Some(next)).unwrap().unwrap()
}

#[test]
fn signed_out_uses_target_for_startup_without_changing_renderer_owner() {
    let (dir, db) = profile(identity::SIGNED_OUT_OWNER);
    let key = identity::scoped_auto_connect_key("target");
    let prefs = json!({(A):true,(B):false});
    put(&db, "global", &key, prefs.clone());
    put(
        &db,
        "global",
        &identity::scoped_auto_connect_key("old"),
        json!({(A):false,(B):true}),
    );
    let (launch, _) = startup(dir.path(), "target");
    assert_eq!(identity::aliases(&launch), vec![(A.into(), "a".into())]);
    assert_eq!(get(&db, "global", &key), Some(prefs));
    assert_eq!(
        get(&db, "global", identity::RENDERER_OWNER),
        Some(json!(identity::SIGNED_OUT_OWNER))
    );
}

#[test]
fn signed_out_never_infers_auto_connect_even_when_historical_accounts_agree() {
    let (dir, db) = profile(identity::SIGNED_OUT_OWNER);
    put(
        &db,
        "global",
        &identity::scoped_auto_connect_key("old"),
        json!({
            (A):true,(B):false,"remote-ssh-discovered:unused":true,"cloud":true
        }),
    );
    put(
        &db,
        "global",
        &identity::scoped_auto_connect_key("other"),
        json!({(A):true,(B):true}),
    );
    let (launch, changed) = startup(dir.path(), "target");
    assert!(!changed);
    assert_eq!(
        get(&db, "global", &identity::scoped_auto_connect_key("target")),
        None
    );
    assert!(identity::aliases(&launch).is_empty());
    assert!(!startup(dir.path(), "target").1);
    assert!(identity::aliases(&startup(dir.path(), identity::SIGNED_OUT_OWNER).0).is_empty());
}

fn sidebar(account: &str, id: &str, keys: Value) -> Value {
    json!({(account):{"sections":[{"hostSectionIds":{"local":"shared"},"id":id,
        "name":account,"itemKeys":keys}],"sectionOrder":[id],"extra":"keep"}})
}

#[test]
fn restores_only_shared_ssh_project_keys_in_native_section_order() {
    let (dir, db) = profile("old");
    let source = identity::scoped_owner_atoms_key("old");
    let dest = identity::scoped_owner_atoms_key("target");
    let donor = sidebar(
        "first",
        "s1",
        json!([
            "codex:project:two",
            "codex:thread:local:private",
            "codex:project:cloud",
            "codex:project:one",
            "codex:project:two",
            "codex:project:deleted"
        ]),
    );
    put(&db, &source, SECTIONS, donor.clone());
    put(&db, &dest, SECTIONS, sidebar("second", "s2", json!([])));
    put(
        &db,
        &source,
        "app-server-pinned-thread-order-v1",
        json!(["private"]),
    );
    assert!(startup(dir.path(), "target").1);
    assert_eq!(
        get(&db, &dest, SECTIONS),
        Some(sidebar(
            "second",
            "s2",
            json!(["codex:project:two", "codex:project:one"])
        ))
    );
    assert_eq!(get(&db, &source, SECTIONS), Some(donor));
    assert_eq!(get(&db, &dest, "app-server-pinned-thread-order-v1"), None);
    assert!(!startup(dir.path(), "target").1);
}

#[test]
fn local_sections_restore_without_ssh_and_pick_up_new_projects_on_switch_back() {
    let (dir, db) = profile("a");
    let a = identity::scoped_owner_atoms_key("a");
    let b = identity::scoped_owner_atoms_key("b");
    put(&db, "global", "remote-projects", json!([]));
    put(&db, "global", identity::CONNECTIONS, json!([]));
    let mut projects = json!({});
    let mut keys = Vec::new();
    for n in 0..9 {
        let id = format!("local-{n}");
        projects[&id] = json!({"id":id});
        keys.push(format!("codex:project:{id}"));
    }
    put(&db, "global", "local-projects", projects);
    put(&db, &a, SECTIONS, sidebar("first", "s1", json!(keys[..6])));
    put(&db, &b, SECTIONS, sidebar("second", "s2", json!([])));

    assert!(startup(dir.path(), "b").1);
    assert_eq!(
        get(&db, &b, SECTIONS),
        Some(sidebar("second", "s2", json!(keys[..6])))
    );
    assert!(!startup(dir.path(), "b").1);

    put(&db, "global", identity::RENDERER_OWNER, json!("b"));
    let mut updated = keys.clone();
    updated[..6].reverse();
    updated.push(keys[8].clone());
    let donor = sidebar("second", "s2", json!(updated));
    put(&db, &b, SECTIONS, donor.clone());
    assert!(startup(dir.path(), "a").1);
    assert_eq!(
        get(&db, &a, SECTIONS),
        Some(sidebar("first", "s1", json!(keys)))
    );
    assert_eq!(get(&db, &b, SECTIONS), Some(donor));
    assert!(!startup(dir.path(), "a").1);
}

#[test]
fn local_sections_preserve_existing_placements_pins_and_ssh_policy() {
    let (dir, db) = profile("old");
    let source = identity::scoped_owner_atoms_key("old");
    let dest = identity::scoped_owner_atoms_key("target");
    put(
        &db,
        "global",
        "local-projects",
        json!({
            "new": {}, "moved": {}, "pin": {}, "global-pin": {},
            "cloud": {"chatGptBacking":{}}, "removed": {}, "mapped": {},
            "retired": {"rootPaths":["/home/.chatgpt-projects/test"]}
        }),
    );
    let host = format!("local:{}", dir.path().display());
    put(
        &db,
        "global",
        "app-server-project-id-by-legacy-project-id-by-host",
        json!({(&host):{"mapped":"native"}}),
    );
    put(
        &db,
        "global",
        "app-server-pending-project-deletions-by-host",
        json!({(&host):{"removed":{}, "other":{"projectId":"native"}}}),
    );
    put(&db, "global", "pinned-project-ids", json!(["global-pin"]));
    put(
        &db,
        &dest,
        "unified-sidebar-pinned-order-v1",
        json!(["codex:project:pin"]),
    );
    put(
        &db,
        &source,
        SECTIONS,
        sidebar(
            "first",
            "s1",
            json!([
                "codex:project:one",
                "codex:project:moved",
                "codex:project:new",
                "codex:project:pin",
                "codex:project:global-pin",
                "codex:project:cloud",
                "codex:project:removed",
                "codex:project:mapped",
                "codex:project:retired",
                "codex:project:unknown",
                "codex:thread:local:private"
            ]),
        ),
    );
    let mut target = sidebar("second", "s2", json!(["codex:thread:local:mine"]));
    target["second"]["sections"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "hostSectionIds":{"local":"different"}, "itemKeys":["codex:project:moved"]
        }));
    put(&db, &dest, SECTIONS, target.clone());
    startup(dir.path(), "target");
    target["second"]["sections"][0]["itemKeys"] =
        json!(["codex:thread:local:mine", "codex:project:new"]);
    assert_eq!(get(&db, &dest, SECTIONS), Some(target));
}

#[test]
fn local_sections_need_an_active_source_and_unambiguous_destination() {
    let (dir, db) = profile(identity::SIGNED_OUT_OWNER);
    let source = identity::scoped_owner_atoms_key("old");
    let dest = identity::scoped_owner_atoms_key("target");
    put(&db, "global", "local-projects", json!({"x":{}}));
    put(
        &db,
        &source,
        SECTIONS,
        sidebar("first", "s1", json!(["codex:project:x"])),
    );
    let mut target = sidebar("second", "s2", json!([]));
    put(&db, &dest, SECTIONS, target.clone());
    startup(dir.path(), "target");
    assert_eq!(get(&db, &dest, SECTIONS), Some(target.clone()));

    put(&db, "global", identity::RENDERER_OWNER, json!("old"));
    target["second"]["sections"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "hostSectionIds":{"local":"shared"}, "itemKeys":["codex:project:other"]
        }));
    put(&db, &dest, SECTIONS, target.clone());
    startup(dir.path(), "target");
    assert_eq!(get(&db, &dest, SECTIONS), Some(target));
}

#[test]
fn signed_out_sidebar_preserves_target_pins_and_rejects_conflicting_sections() {
    let (dir, db) = profile(identity::SIGNED_OUT_OWNER);
    let dest = identity::scoped_owner_atoms_key("target");
    let one = "codex:project:one";
    let two = "codex:project:two";
    put(
        &db,
        &identity::scoped_owner_atoms_key("old"),
        SECTIONS,
        sidebar("first", "s1", json!([two, one])),
    );
    put(&db, &dest, SECTIONS, sidebar("second", "s2", json!([])));
    put(&db, &dest, "unified-sidebar-pinned-order-v1", json!([one]));
    let mut other = sidebar("other", "s3", json!([two]));
    other["other"]["sections"][0]["hostSectionIds"]["local"] = json!("different");
    let third = identity::scoped_owner_atoms_key("third");
    put(&db, &third, SECTIONS, other);
    startup(dir.path(), "target");
    assert_eq!(
        get(&db, &dest, SECTIONS),
        Some(sidebar("second", "s2", json!([])))
    );
    put(&db, &third, SECTIONS, sidebar("other", "s3", json!([two])));
    startup(dir.path(), "target");
    assert_eq!(
        get(&db, &dest, SECTIONS),
        Some(sidebar("second", "s2", json!([two])))
    );
}

#[test]
fn no_cross_account_fabrication_or_replacement_of_nonempty_sections() {
    let (dir, db) = profile("old");
    let dest = identity::scoped_owner_atoms_key("target");
    put(
        &db,
        &identity::scoped_owner_atoms_key("old"),
        SECTIONS,
        sidebar("first", "s1", json!(["codex:project:one"])),
    );
    startup(dir.path(), "target");
    assert_eq!(get(&db, &dest, SECTIONS), None);
    let existing = sidebar("second", "s2", json!(["codex:project:other"]));
    put(&db, &dest, SECTIONS, existing.clone());
    startup(dir.path(), "target");
    assert_eq!(get(&db, &dest, SECTIONS), Some(existing));
}

#[test]
fn syncs_only_current_local_pin_order_and_never_migration_receipts() {
    let (dir, db) = profile(identity::SIGNED_OUT_OWNER);
    let dest = identity::scoped_owner_atoms_key("target");
    let registry = Connection::open(dir.path().join("state_5.sqlite")).unwrap();
    registry.execute_batch(
        "CREATE TABLE threads(id TEXT PRIMARY KEY, archived INTEGER, thread_section_id TEXT, section_position INTEGER);
         CREATE TABLE thread_sections(id TEXT PRIMARY KEY, name TEXT);
         INSERT INTO thread_sections VALUES ('p','Pinned'),('g','Group');
         INSERT INTO threads VALUES ('first',0,'p',200),('second',0,'p',300),
            ('remote',0,'p',100),('old',1,'p',400),('unpin',0,NULL,500),('group',0,'g',600);"
    ).unwrap();
    put(
        &db,
        "global",
        "thread-project-membership-host-ids",
        json!({
            "first":"local","second":"local","remote":A,"old":"local","unpin":"local","group":"local"
        }),
    );
    put(
        &db,
        "global",
        "app-server-migrated-pinned-thread-ids-by-host",
        json!({"local":["unpin","old"]}),
    );
    for (owner, key, other) in [
        (
            "cleared",
            "unified-sidebar-pinned-order-v1",
            "app-server-pinned-thread-order-v1",
        ),
        (
            "cleared-threads",
            "app-server-pinned-thread-order-v1",
            "unified-sidebar-pinned-order-v1",
        ),
    ] {
        let scope = identity::scoped_owner_atoms_key(owner);
        put(&db, &scope, key, json!([]));
        startup(dir.path(), owner);
        assert_eq!(get(&db, &scope, key), Some(json!([])));
        assert_eq!(get(&db, &scope, other), None);
    }
    assert!(startup(dir.path(), "target").1);
    assert_eq!(
        get(&db, &dest, "app-server-pinned-thread-order-v1"),
        Some(json!(["first", "second"]))
    );
    assert_eq!(
        get(&db, &dest, "unified-sidebar-pinned-order-v1"),
        Some(json!([
            "codex:thread:local:first",
            "codex:thread:local:second"
        ]))
    );
    assert!(!startup(dir.path(), "target").1);
    put(
        &db,
        &dest,
        "unified-sidebar-pinned-order-v1",
        json!(["chatgpt:private"]),
    );
    put(&db, &dest, "app-server-pinned-thread-order-v1", json!([]));
    startup(dir.path(), "target");
    assert_eq!(
        get(&db, &dest, "unified-sidebar-pinned-order-v1"),
        Some(json!(["chatgpt:private"]))
    );
    assert_eq!(
        get(&db, &dest, "app-server-pinned-thread-order-v1"),
        Some(json!([]))
    );
    registry
        .execute("UPDATE threads SET thread_section_id=NULL", [])
        .unwrap();
    startup(dir.path(), "fresh");
    assert_eq!(
        get(
            &db,
            &identity::scoped_owner_atoms_key("fresh"),
            "unified-sidebar-pinned-order-v1"
        ),
        None
    );
}

#[test]
fn preserves_explicit_opt_out_and_ignores_invalid_switches() {
    let (dir, db) = profile(identity::SIGNED_OUT_OWNER);
    let target = identity::scoped_auto_connect_key("target");
    put(
        &db,
        "global",
        &identity::scoped_auto_connect_key("old"),
        json!({(A):true,(B):"true"}),
    );
    let (launch, _) = startup(dir.path(), "fresh");
    assert!(identity::aliases(&launch).is_empty());
    put(&db, "global", &target, json!({(A):false}));
    put(
        &db,
        "global",
        &identity::scoped_auto_connect_key(identity::SIGNED_OUT_OWNER),
        json!({(A):true}),
    );
    let (fresh, _) = startup(dir.path(), "fresh");
    assert_eq!(identity::aliases(&fresh), vec![(A.into(), "a".into())]);
    let (launch, _) = startup(dir.path(), "target");
    assert!(identity::aliases(&launch).is_empty());
    assert_eq!(get(&db, "global", &target), Some(json!({(A):false})));
}

#[test]
fn failed_global_write_rolls_back_scoped_changes() {
    let (dir, db) = profile("old");
    let source = identity::scoped_owner_atoms_key("old");
    let dest = identity::scoped_owner_atoms_key("target");
    let empty = sidebar("second", "s2", json!([]));
    put(
        &db,
        &source,
        SECTIONS,
        sidebar("first", "s1", json!(["codex:project:one"])),
    );
    put(&db, &dest, SECTIONS, empty.clone());
    put(
        &db,
        "global",
        &identity::scoped_auto_connect_key("old"),
        json!({(A):true}),
    );
    db.execute_batch(
        "CREATE TRIGGER fail_write BEFORE INSERT ON settings WHEN NEW.scope='global'
        BEGIN SELECT RAISE(ABORT, 'test'); END;",
    )
    .unwrap();
    assert!(prepare_sqlite_startup(dir.path(), Some("target")).is_err());
    assert_eq!(get(&db, &dest, SECTIONS), Some(empty));
}

#[test]
fn empty_switch_map_and_ambiguous_target_layout_stay_untouched() {
    let (dir, db) = profile(identity::SIGNED_OUT_OWNER);
    let key = identity::scoped_auto_connect_key("target");
    put(
        &db,
        "global",
        &identity::scoped_auto_connect_key("old"),
        json!({(A):true}),
    );
    put(&db, "global", &key, json!({}));
    let dest = identity::scoped_owner_atoms_key("target");
    put(
        &db,
        &identity::scoped_owner_atoms_key("old"),
        SECTIONS,
        sidebar("old", "s0", json!(["codex:project:one"])),
    );
    let mut ambiguous = sidebar("one", "s1", json!([]));
    ambiguous["two"] = sidebar("two", "s2", json!([]))["two"].clone();
    put(&db, &dest, SECTIONS, ambiguous.clone());
    let (launch, changed) = startup(dir.path(), "target");
    assert!(!changed);
    assert!(identity::aliases(&launch).is_empty());
    assert_eq!(get(&db, &dest, SECTIONS), Some(ambiguous));
    assert_eq!(get(&db, "global", &key), Some(json!({})));
}

#[test]
fn direct_switch_uses_active_owner_and_same_account_restart_preserves_empty_group() {
    let (dir, db) = profile("old");
    let dest = identity::scoped_owner_atoms_key("target");
    let other = identity::scoped_owner_atoms_key("other");
    let empty = sidebar("new", "s0", json!([]));
    put(&db, &dest, SECTIONS, empty.clone());
    put(
        &db,
        &other,
        SECTIONS,
        sidebar("older", "s1", json!(["codex:project:two"])),
    );
    put(
        &db,
        "global",
        &identity::scoped_auto_connect_key("old"),
        json!({(B):false,(A):true}),
    );
    put(
        &db,
        "global",
        &identity::scoped_auto_connect_key("other"),
        json!({(B):true}),
    );
    let (launch, _) = startup(dir.path(), "target");
    assert_eq!(identity::aliases(&launch), vec![(A.into(), "a".into())]);
    assert_eq!(get(&db, &dest, SECTIONS), Some(empty.clone()));
    put(&db, "global", identity::RENDERER_OWNER, json!("target"));
    assert!(!startup(dir.path(), "target").1);
    assert_eq!(get(&db, &dest, SECTIONS), Some(empty));
}

#[test]
fn switching_uses_global_thread_membership_before_legacy_owner_data() {
    let (dir, db) = profile("old");
    let assignments = "thread-project-assignments";
    let ungrouped = "projectless-thread-ids";
    let hosts = "thread-project-membership-host-ids";
    let projects = "local-projects";
    let mapping = "app-server-project-id-by-legacy-project-id-by-host";
    let scoped = |key| identity::scoped_owner_value_key(key, "old");
    let a = json!({"projectKind":"local","projectId":"a","projectOrigin":"chatgpt"});
    let b = json!({"projectKind":"local","projectId":"b"});
    put(&db, "global", assignments, json!({"moved":b, "grouped":b}));
    put(&db, "global", ungrouped, json!(["removed"]));
    put(&db, "global", hosts, json!({"moved":"local"}));
    put(&db, "global", projects, json!({"b":{"rootPaths":["/new"]}}));
    put(&db, "global", mapping, json!({"local":{"b":"server-b"}}));
    put(
        &db,
        "global",
        &scoped(assignments),
        json!({
            "moved":a, "removed":a, "missing":b
        }),
    );
    put(
        &db,
        "global",
        &scoped(ungrouped),
        json!(["grouped", "other"]),
    );
    put(
        &db,
        "global",
        &scoped(hosts),
        json!({"moved":"remote","missing":"local"}),
    );
    put(
        &db,
        "global",
        &scoped(projects),
        json!({"b":{"rootPaths":["/old"]}}),
    );
    put(
        &db,
        "global",
        &scoped(mapping),
        json!({"local":{"b":"old-b","c":"server-c"}}),
    );

    startup(dir.path(), "target");
    let expected = json!({"moved":b, "grouped":b, "missing":b});
    assert_eq!(get(&db, "global", assignments), Some(expected.clone()));
    assert_eq!(
        get(&db, "global", ungrouped),
        Some(json!(["removed", "other"]))
    );
    assert_eq!(
        get(&db, "global", hosts),
        Some(json!({"moved":"local","missing":"local"}))
    );
    assert_eq!(
        get(&db, "global", projects),
        Some(json!({"b":{"rootPaths":["/new"]}}))
    );
    assert_eq!(
        get(&db, "global", mapping),
        Some(json!({"local":{"b":"server-b","c":"server-c"}}))
    );
    for owner in ["old", "target"] {
        let key = identity::scoped_owner_value_key(assignments, owner);
        assert_eq!(get(&db, "global", &key), Some(expected.clone()));
    }
    put(&db, "global", identity::RENDERER_OWNER, json!("target"));
    assert!(!startup(dir.path(), "old").1);
}

#[test]
fn repair_does_not_restore_stale_assignments_or_projectless_flags() {
    let (dir, db) = profile("old");
    let assignments = "thread-project-assignments";
    let ungrouped = "projectless-thread-ids";
    let a = json!({"projectKind":"local","projectId":"a"});
    let b = json!({"projectKind":"local","projectId":"b"});
    let before = json!({(assignments):{"t":a}, (ungrouped):[]});
    let after = json!({(assignments):{"t":b}, (ungrouped):[]});
    put(&db, "global", assignments, before[assignments].clone());
    put(&db, "global", ungrouped, json!([]));
    put(
        &db,
        "global",
        &identity::scoped_owner_value_key(assignments, "old"),
        json!({"t":a}),
    );
    put(
        &db,
        "global",
        &identity::scoped_owner_value_key(ungrouped, "third"),
        json!(["t"]),
    );
    sync_repaired_project_state_to_sqlite(dir.path(), &before, &after).unwrap();
    assert_eq!(
        get(&db, "global", assignments),
        Some(after[assignments].clone())
    );
    assert_eq!(get(&db, "global", ungrouped), Some(json!([])));
}

#[test]
fn switch_syncs_local_order_and_expansion_without_copying_private_projects() {
    let (dir, db) = profile("team");
    let team = identity::scoped_owner_atoms_key("team");
    let pro = identity::scoped_owner_atoms_key("pro");
    let order = "unified-sidebar-project-order-v1";
    let list = "sidebar-project-list-expanded-v1";
    let a = "sidebar-project-expanded-v1-codex:a";
    let b = "sidebar-project-expanded-v1-codex:b";
    let remote = "sidebar-project-expanded-v1-codex:two";
    put(
        &db,
        "global",
        "local-projects",
        json!({"a":{}, "b":{}, "c":{}}),
    );
    put(&db, "global", "project-order", json!(["a", "b", "c"]));
    put(
        &db,
        &team,
        order,
        json!(["codex:project:c", "codex:project:one", "codex:project:a"]),
    );
    put(
        &db,
        &pro,
        order,
        json!(["codex:project:a", "codex:project:two", "codex:project:b"]),
    );
    put(&db, &team, list, json!(true));
    put(&db, &team, a, json!(false));
    put(&db, &pro, a, json!(true));
    put(&db, &pro, b, json!(false));
    put(&db, &pro, remote, json!(false));
    put(&db, &team, remote, json!(true));
    assert!(startup(dir.path(), "pro").1);
    assert_eq!(
        get(&db, &pro, order),
        Some(json!([
            "codex:project:c",
            "codex:project:two",
            "codex:project:a",
            "codex:project:b"
        ]))
    );
    assert_eq!(get(&db, &pro, list), Some(json!(true)));
    assert_eq!(get(&db, &pro, a), Some(json!(false)));
    assert_eq!(get(&db, &pro, b), None);
    assert_eq!(get(&db, &pro, remote), Some(json!(false)));
    assert!(!startup(dir.path(), "pro").1);
    put(&db, "global", identity::RENDERER_OWNER, json!("pro"));
    put(&db, &pro, a, json!(true));
    put(
        &db,
        &pro,
        order,
        json!(["codex:project:b", "codex:project:c", "codex:project:a"]),
    );
    assert!(startup(dir.path(), "team").1);
    assert_eq!(get(&db, &team, a), Some(json!(true)));
    assert_eq!(
        get(&db, &team, order),
        Some(json!([
            "codex:project:b",
            "codex:project:one",
            "codex:project:c",
            "codex:project:a"
        ]))
    );
}

#[test]
fn project_layout_stays_put_on_restart_signout_and_unsupported_orders() {
    let (dir, db) = profile("team");
    let order = "unified-sidebar-project-order-v1";
    let team = identity::scoped_owner_atoms_key("team");
    let pro = identity::scoped_owner_atoms_key("pro");
    put(&db, "global", "local-projects", json!({"a":{}, "b":{}}));
    put(&db, "global", "project-order", json!(["a", "b"]));
    put(&db, &team, order, json!(["codex:project:b"]));
    startup(dir.path(), "team");
    assert_eq!(get(&db, &team, order), Some(json!(["codex:project:b"])));
    startup(dir.path(), identity::SIGNED_OUT_OWNER);
    assert_eq!(
        get(
            &db,
            &identity::scoped_owner_atoms_key(identity::SIGNED_OUT_OWNER),
            order
        ),
        None
    );
    put(&db, &pro, order, json!({"unknown":true}));
    startup(dir.path(), "pro");
    assert_eq!(get(&db, &pro, order), Some(json!({"unknown":true})));
    put(
        &db,
        "global",
        identity::RENDERER_OWNER,
        json!(identity::SIGNED_OUT_OWNER),
    );
    startup(dir.path(), "team");
    assert_eq!(get(&db, &team, order), Some(json!(["codex:project:b"])));
}
