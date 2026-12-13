use super::*;
use serde_json::json;
use std::fs;

fn profile(root: &Path, home: &str, thread: &str) -> LocalProfile {
    LocalProfile::fixture(root.join(home), root.join("codex_native_api"), thread)
}

fn item(role: &str, text: &str) -> Value {
    json!({"type":"message", "role":role, "content":text})
}

#[test]
fn grant_is_bound_to_the_attached_home_and_api_key_and_is_not_forwarded() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let cipher = cipher(home, true).unwrap();
    let grant = seal(&cipher, home, "first", None).unwrap();
    assert_eq!(seal(&cipher, home, "first", Some(&grant)).unwrap(), grant);
    assert_eq!(unseal(&cipher, &grant, "first").as_deref(), Some(home));
    assert!(unseal(&cipher, &grant, "another").is_none());
    assert!(unseal(&cipher, &format!("{grant}a"), "first").is_none());
    assert!(unseal(&cipher, &format!("v1.{}", home.display()), "first").is_none());
    assert_ne!(
        seal(&cipher, &home.join("copy"), "first", Some(&grant)).unwrap(),
        grant
    );
    let mut headers = axum::http::HeaderMap::new();
    let local = Some(std::net::Ipv4Addr::LOCALHOST.into());
    headers.insert("authorization", "Bearer first".parse().unwrap());
    headers.insert("x-forwarded-for", "127.0.0.1".parse().unwrap());
    headers.insert("x-cockpit-instance-id", "first".parse().unwrap());
    assert!(local_credentials(local, &headers).is_none());
    headers.insert(PROFILE_HEADER, grant.parse().unwrap());
    assert!(local_credentials(None, &headers).is_none());
    assert!(local_credentials(Some("192.0.2.1".parse().unwrap()), &headers).is_none());
    assert_eq!(
        local_credentials(local, &headers),
        Some((grant.as_str(), "first"))
    );
    assert!(!super::super::server::outbound_headers(&headers).contains_key(PROFILE_HEADER));
    let config = format!(
        r#"
model_provider = "codex_local_access"
[model_providers.codex_local_access]
base_url = "http://localhost:51888/v1"
experimental_bearer_token = "first"
http_headers = {{ "{PROFILE_HEADER}" = "{grant}" }}
"#
    );
    let path = home.join("config.toml");
    fs::write(&path, &config).unwrap();
    assert!(attached(home, &grant, "first").is_some());
    assert!(attached(home, &grant, "another").is_none());
    assert_eq!(fs::read_to_string(&path).unwrap(), config);
    fs::write(&path, config.replace("localhost", "example.org")).unwrap();
    assert!(attached(home, &grant, "first").is_none());
    fs::write(&path, config.replace(&grant, "removed")).unwrap();
    assert!(attached(home, &grant, "first").is_none());
}

#[tokio::test]
async fn owner_survives_account_switch_without_crossing_home_or_request_boundaries() {
    let temp = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let a = profile(temp.path(), "first", &id);
    let b = profile(temp.path(), "second", &id);
    assert_ne!(a.scope(), b.scope());
    assert_eq!(a.scope(), profile(temp.path(), "first", &id).scope());
    assert_eq!(a.sessions_root(false), b.sessions_root(false));
    assert_ne!(a.sessions_root(false), a.sessions_root(true));
    assert!(a.read(&id, &json!({})).await.unwrap().is_none());
    a.seed_rollout(&id, &[item("user", "one"), item("assistant", "done")]);
    b.seed_rollout(&id, &[item("user", "two"), item("assistant", "other")]);
    assert!(a.read("../other", &json!({})).await.unwrap().is_none());
    assert_eq!(
        a.read(&id, &json!({})).await.unwrap().unwrap()[0]["content"],
        "one"
    );
    assert_eq!(
        b.read(&id, &json!({})).await.unwrap().unwrap()[0]["content"],
        "two"
    );
}

#[tokio::test]
async fn replay_drops_in_progress_turn_and_rolled_back_compaction() {
    let temp = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let mut local = profile(temp.path(), "home", &id);
    local.turn = Some("now".into());
    let summary = item("user", "summary");
    let finished = item("assistant", "prior");
    let call = json!({"type":"function_call","call_id":"call-1","name":"search","arguments":"{}"});
    let output = json!({"type":"function_call_output","call_id":"call-1","output":"answer"});
    let lines = vec![
        json!({"type":"session_meta","payload":{"id":id}}),
        json!({"type":"event_msg","payload":{"type":"task_started","turn_id":"old"}}),
        json!({"type":"response_item","payload":item("user","obsolete")}),
        json!({"type":"compacted","payload":{"replacement_history":[summary]}}),
        json!({"type":"response_item","payload":call}),
        json!({"type":"response_item","payload":output}),
        json!({"type":"response_item","payload":finished}),
        json!({"type":"event_msg","payload":{"type":"task_complete","turn_id":"old"}}),
        json!({"type":"event_msg","payload":{"type":"turn_started","turn_id":"removed"}}),
        json!({"type":"compacted","payload":{"message":"removed"}}),
        json!({"type":"event_msg","payload":{"type":"turn_complete","turn_id":"removed"}}),
        json!({"type":"event_msg","payload":{"type":"thread_rolled_back","num_turns":1}}),
        json!({"type":"event_msg","payload":{"type":"task_started","turn_id":"now"}}),
        json!({"type":"response_item","payload":item("user","new turn")}),
    ];
    let path = local.write_fixture(&id, &lines);
    let original = fs::read(&path).unwrap();
    assert_eq!(
        local.read(&id, &json!({})).await.unwrap().unwrap(),
        vec![summary, call, output, finished]
    );
    assert_eq!(fs::read(path).unwrap(), original);
}

#[tokio::test]
async fn paginated_branch_uses_only_the_frozen_prefix_of_a_compressed_parent() {
    let temp = tempfile::tempdir().unwrap();
    let branch = uuid::Uuid::new_v4().to_string();
    let parent = uuid::Uuid::new_v4().to_string();
    let local = profile(temp.path(), "home", &branch);
    let previous = item("assistant", "shared");
    let ancestor = local.write_fixture(&parent, &[
        json!({"ordinal":0,"type":"session_meta","payload":{"id":parent,"history_mode":"paginated"}}),
        json!({"ordinal":1,"type":"response_item","payload":previous}),
        json!({"ordinal":2,"type":"response_item","payload":item("assistant","other branch")}),
    ]);
    let source = fs::read(&ancestor).unwrap();
    let cut = source
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\n')
        .nth(1)
        .unwrap()
        .0
        + 1;
    let compressed = ancestor.with_extension("jsonl.zst");
    fs::write(&compressed, zstd::encode_all(source.as_slice(), 1).unwrap()).unwrap();
    fs::remove_file(&ancestor).unwrap();
    let child = item("assistant", "branch");
    let write_branch = |bytes| {
        local.write_fixture(&branch, &[
        json!({"ordinal":2,"type":"session_meta","payload":{"id":branch,"history_mode":"paginated",
            "history_base":{"thread_id":parent,"end_ordinal_exclusive":2,"end_byte_offset":bytes}}}),
        json!({"ordinal":3,"type":"response_item","payload":child}),
    ])
    };
    write_branch(cut);
    assert_eq!(
        local.read(&branch, &json!({})).await.unwrap().unwrap(),
        vec![previous, child.clone()]
    );
    write_branch(cut + 1);
    assert_eq!(
        local.read(&branch, &json!({})).await.unwrap_err().status,
        409
    );
    assert!(!ancestor.exists());
    assert!(compressed.exists());
}

#[tokio::test]
async fn rejects_stale_response_mismatched_metadata_and_an_index_outside_the_profile() {
    let temp = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let local = profile(temp.path(), "home", &id);
    let path = local.write_fixture(
        &id,
        &[
            json!({"type":"session_meta","payload":{"id":id}}),
            json!({"type":"event_msg","payload":{"type":"task_started"}}),
            json!({"type":"response_item","payload":item("assistant","answer")}),
            json!({"type":"token_usage_record","payload":{"response_id":"r1"}}),
            json!({"type":"event_msg","payload":{"type":"task_complete"}}),
        ],
    );
    assert!(local
        .read(&id, &json!({"previous_response_id":"r2"}))
        .await
        .unwrap()
        .is_none());
    assert!(local
        .read(&id, &json!({"previous_response_id":"r1"}))
        .await
        .unwrap()
        .is_some());
    let outside = temp.path().join(path.file_name().unwrap());
    fs::copy(&path, &outside).unwrap();
    fs::write(
        &path,
        json!({"type":"session_meta","payload":{"id":uuid::Uuid::new_v4()}}).to_string(),
    )
    .unwrap();
    assert_eq!(local.read(&id, &json!({})).await.unwrap_err().status, 409);
    let db = rusqlite::Connection::open(local.home.join("state_5.sqlite")).unwrap();
    db.execute(
        "UPDATE threads SET rollout_path=?1",
        [outside.to_str().unwrap()],
    )
    .unwrap();
    assert_eq!(local.read(&id, &json!({})).await.unwrap_err().status, 409);
}
