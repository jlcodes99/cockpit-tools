use super::*;

struct Fixture {
    root: tempfile::TempDir,
    previous: [Option<std::ffi::OsString>; 2],
    _env: std::sync::MutexGuard<'static, ()>,
}
impl Fixture {
    fn new() -> Self {
        static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let env = ENV_LOCK.lock()
            .unwrap_or_else(|e| e.into_inner());
        let root = tempfile::tempdir().unwrap();
        let keys = ["COCKPIT_TOOLS_TEST_DATA_DIR", "COCKPIT_TOOLS_DATA_DIR"];
        let previous = keys.map(std::env::var_os);
        for key in keys {
            std::env::set_var(key, root.path());
        }
        Self {
            root,
            previous,
            _env: env,
        }
    }
    fn account(&self, name: &str) -> Account {
        account::upsert_account(
            format!("{name}@fixture.invalid"),
            Some(name.into()),
            crate::models::token::TokenData::new(
                format!("fixture-access-{name}"),
                format!("fixture-refresh-{name}"),
                3600,
                None,
                None,
                None,
            ),
        )
        .unwrap()
    }
    fn saved(&self, id: &str, source: &str) -> String {
        let catalog = super::super::codex_proxy_subscription_parser::parse(
            "http://fixture-user:PRIVATE_PASSWORD@node.invalid:8080#Fixture",
        )
        .unwrap();
        let raw = binding::encode(
            source,
            "Fixture source",
            &catalog.nodes[0].id,
            &catalog,
            &BTreeMap::new(),
        )
        .unwrap();
        let decoded = binding::decode(&raw).unwrap();
        let setting = Setting {
            snapshot: Some(raw.clone()),
            reference: Some(super::super::codex_unified_proxy::Reference {
                source_id: decoded.source_id,
                source_name: decoded.source_name,
                item_id: decoded.item_id,
                name: decoded.name,
                group_id: None,
                selections: BTreeMap::new(),
            }),
            direct: None,
            disabled: false,
            error: None,
            revision: 1,
        };
        mutate(|store| {
            store.targets.insert(id.into(), setting);
            Ok(())
        })
        .unwrap();
        raw
    }
    fn catalog(&self, source: &str, item: &str, password: &str) {
        let mut parsed = super::super::codex_proxy_subscription_parser::parse(&format!(
            "http://fixture-user:{password}@node.invalid:8080#Fixture"
        ))
        .unwrap();
        parsed.nodes[0].id = item.into();
        let value = serde_json::json!({"version":1,"sources":[{
            "id":source,"name":"Fixture source","kind":"manual","url":null,
            "catalog":parsed,"updated_at":1,"last_attempt_at":null,"auto_update":false,
            "error":null,"revision":"v1","parser_version":4
        }]});
        let encrypted =
            secure_account_storage::serialize_account_file("codex-proxy-sources", &value).unwrap();
        atomic_write::write_secret_string_atomic(
            &self.root.path().join("codex-proxy-sources.json"),
            &encrypted,
        )
        .unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        for (key, old) in ["COCKPIT_TOOLS_TEST_DATA_DIR", "COCKPIT_TOOLS_DATA_DIR"]
            .into_iter()
            .zip(&self.previous)
        {
            match old {
                Some(old) => std::env::set_var(key, old),
                None => std::env::remove_var(key),
            }
        }
    }
}

#[tokio::test]
async fn missing_store_preserves_legacy_then_clear_tombstone_prevents_resurrection() {
    let fixture = Fixture::new();
    let mut account = fixture.account("legacy");
    assert_eq!(
        launch_proxy(&account.id).await.unwrap(),
        LaunchProxy::Follow
    );
    assert!(!path().unwrap().exists());
    account.egress_proxy_url = Some("http://user:PRIVATE_LEGACY@127.0.0.1:8080".into());
    account::save_account(&account).unwrap();
    assert!(get(account.id.clone()).await.unwrap().legacy_bound);
    match launch_proxy(&account.id).await.unwrap() {
        LaunchProxy::Legacy(url) => assert!(url.contains("PRIVATE_LEGACY")),
        other => panic!("legacy URL must stay env-only: {other:?}"),
    }
    let public = serde_json::to_string(&get(account.id.clone()).await.unwrap()).unwrap();
    assert!(!public.contains("PRIVATE_LEGACY"));
    clear(account.id.clone()).await.unwrap();
    // Even an old credential-refresh snapshot cannot resurrect the discarded URL.
    account::save_account(&account).unwrap();
    assert_eq!(
        launch_proxy(&account.id).await.unwrap(),
        LaunchProxy::Follow
    );
    assert!(!get(account.id.clone()).await.unwrap().legacy_bound);
    assert!(
        super::super::codex_proxy_runtime::load(&route_id(&account.id))
            .await
            .unwrap()
            .egress_proxy_disabled
    );
}

#[tokio::test]
async fn encrypted_snapshot_is_redacted_and_stale_reference_never_falls_back_to_legacy() {
    let fixture = Fixture::new();
    let mut account = fixture.account("secret");
    account.egress_proxy_url = Some("http://127.0.0.1:9".into());
    account::save_account(&account).unwrap();
    let raw = fixture.saved(&account.id, "missing-source");
    let encrypted = std::fs::read_to_string(path().unwrap()).unwrap();
    for secret in [&raw, "PRIVATE_PASSWORD", "node.invalid", "cockpit-proxy://"] {
        assert!(!encrypted.contains(secret));
    }
    assert_eq!(
        read().unwrap().targets[&account.id].snapshot.as_deref(),
        Some(raw.as_str())
    );
    let response = get(account.id.clone()).await.unwrap();
    assert_eq!(response.error.as_deref(), Some(STALE));
    assert!(!response.legacy_bound);
    let response = serde_json::to_string(&response).unwrap();
    for secret in [&raw, "PRIVATE_PASSWORD", "node.invalid", "snapshot"] {
        assert!(!response.contains(secret));
    }
    assert_eq!(launch_proxy(&account.id).await.unwrap_err(), STALE);
    assert!(
        super::super::codex_proxy_runtime::load(&route_id(&account.id))
            .await
            .is_err()
    );
    assert!(
        fixture
            .root
            .path()
            .join("codex_accounts")
            .try_exists()
            .unwrap_or(false)
            == false
    );
}

#[tokio::test]
async fn invalid_selection_preserves_previous_snapshot_and_other_account() {
    let fixture = Fixture::new();
    let a = fixture.account("first");
    let b = fixture.account("second");
    assert_ne!(a.id, b.id, "isolation fixtures must be distinct accounts");
    fixture.saved(&a.id, "saved-source");
    fixture.saved(&b.id, "other-source");
    let before = std::fs::read(path().unwrap()).unwrap();
    assert!(bind(
        a.id.clone(),
        "missing-source".into(),
        "missing-node".into(),
        BTreeMap::new(),
        None
    )
    .await
    .is_err());
    assert_eq!(std::fs::read(path().unwrap()).unwrap(), before);
    clear(a.id.clone()).await.unwrap();
    let store = read().unwrap();
    assert!(store.targets[&a.id].snapshot.is_none());
    assert!(store.targets[&b.id].snapshot.is_some());
}

#[tokio::test]
async fn refresh_retains_saved_parameters_and_missing_item_marks_stale() {
    let fixture = Fixture::new();
    let a = fixture.account("refresh");
    let raw = fixture.saved(&a.id, "source");
    let item = binding::decode(&raw).unwrap().item_id;
    fixture.catalog("source", &item, "CHANGED_PASSWORD");
    assert!(catalog::reference_exists("source", &item).await.unwrap());
    resync_source("source", false).await.unwrap();
    let store = read().unwrap();
    assert_eq!(store.targets[&a.id].snapshot.as_deref(), Some(raw.as_str()));
    assert!(store.targets[&a.id].error.is_none());
    assert!(get(a.id.clone()).await.unwrap().error.is_none());
    assert!(!store.targets[&a.id]
        .snapshot
        .as_ref()
        .unwrap()
        .contains("CHANGED_PASSWORD"));
    let route = load_route(&a.id).await.unwrap();
    assert_eq!(route.egress_proxy_url.as_deref(), Some(raw.as_str()));
    fixture.catalog("source", "replacement-item", "CHANGED_PASSWORD");
    resync_source("source", false).await.unwrap();
    assert_eq!(read().unwrap().targets[&a.id].error.as_deref(), Some(STALE));
    assert_eq!(launch_proxy(&a.id).await.unwrap_err(), STALE);
}

#[tokio::test]
async fn removal_keeps_failed_closed_reference_and_does_not_rebuild_snapshot() {
    let fixture = Fixture::new();
    let a = fixture.account("removed");
    let raw = fixture.saved(&a.id, "source");
    let deps = dependencies("source").await.unwrap();
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].target_id, route_id(&a.id));
    assert!(deps[0].name.starts_with("Antigravity"));
    resync_source("source", true).await.unwrap();
    let store = read().unwrap();
    assert_eq!(store.targets[&a.id].snapshot.as_deref(), Some(raw.as_str()));
    assert_eq!(store.targets[&a.id].error.as_deref(), Some(STALE));
    assert_eq!(launch_proxy(&a.id).await.unwrap_err(), STALE);
    assert!(get(a.id.clone()).await.unwrap().binding.is_some());
}

#[tokio::test]
async fn account_deletion_removes_secret_and_rejects_orphan_detail_files() {
    let fixture = Fixture::new();
    let a = fixture.account("delete");
    let b = fixture.account("keep");
    assert_ne!(a.id, b.id, "deletion fixtures must be distinct accounts");
    fixture.saved(&a.id, "source");
    fixture.saved(&b.id, "source");
    let detail_path = account::get_accounts_dir().unwrap().join(format!("{}.json", a.id));
    let stale_detail = std::fs::read(&detail_path).unwrap();
    account::delete_account(&a.id).unwrap();
    assert!(!read().unwrap().targets.contains_key(&a.id));
    assert!(read().unwrap().targets.contains_key(&b.id));
    // Restoring a stale detail file is not enough: the active index owns membership.
    std::fs::write(detail_path, stale_detail).unwrap();
    assert!(get(a.id.clone()).await.is_err());
    assert!(launch_proxy(&a.id).await.is_err());
    assert!(load_route(&a.id).await.is_err());
}

#[tokio::test]
async fn corrupt_store_is_not_mistaken_for_unconfigured_or_legacy() {
    let fixture = Fixture::new();
    let a = fixture.account("corrupt");
    std::fs::write(path().unwrap(), b"{broken").unwrap();
    assert_eq!(get(a.id.clone()).await.err().unwrap(), STORAGE);
    assert_eq!(launch_proxy(&a.id).await.unwrap_err(), STORAGE);
    assert!(clear(a.id).await.is_err());
    assert_eq!(std::fs::read(path().unwrap()).unwrap(), b"{broken");
}

#[tokio::test]
async fn stable_entry_rejects_stale_cleared_and_deleted_routes_without_direct_fallback() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let fixture = Fixture::new();
    let a = fixture.account("stable-closed");
    fixture.saved(&a.id, "missing-source");
    super::super::codex_unified_proxy::enable(
        super::super::codex_unified_proxy::Reference::default(),
        "cockpit-proxy://must-not-inherit".into(),
    )
    .unwrap();
    let route = route_id(&a.id);
    tokio::time::timeout(Duration::from_secs(10), async {
        let entry = super::super::codex_proxy_desktop_router::ensure_account_entry(&route)
            .await
            .unwrap();
        assert_eq!(
            entry,
            super::super::codex_proxy_desktop_router::ensure_account_entry(&route)
                .await
                .unwrap()
        );
        let port = reqwest::Url::parse(&entry).unwrap().port().unwrap();
        let target = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let target_port = target.local_addr().unwrap().port();
        for stage in 0..3 {
            let mut client = tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
                .await
                .unwrap();
            let mut response = [0; 12];
            let rejected = async {
                client
                    .write_all(
                        format!(
                            "CONNECT 127.0.0.1:{target_port} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"
                        )
                        .as_bytes(),
                    )
                    .await?;
                client.read_exact(&mut response).await
            }
            .await;
            match rejected {
                Ok(_) => assert_eq!(&response, b"HTTP/1.1 502", "stage {stage} must fail closed"),
                // Ownership/staleness is checked before reading the handshake:
                // those routes may close without sending an HTTP response.
                Err(error) if stage != 1 => assert!(
                    matches!(
                        error.kind(),
                        std::io::ErrorKind::ConnectionReset
                            | std::io::ErrorKind::BrokenPipe
                            | std::io::ErrorKind::UnexpectedEof
                    ),
                    "stage {stage}: {error}"
                ),
                Err(error) => panic!("cleared route must return HTTP 502: {error}"),
            }
            assert!(
                tokio::time::timeout(Duration::from_millis(30), target.accept())
                    .await
                    .is_err()
            );
            match stage {
                0 => {
                    clear(a.id.clone()).await.unwrap();
                }
                1 => {
                    account::delete_account(&a.id).unwrap();
                }
                _ => {}
            }
        }
    })
    .await
    .expect("stable-entry failure paths must be bounded");
    super::super::codex_proxy_runtime::release_deleted_account(&route);
}

#[tokio::test]
async fn binding_cannot_race_a_no_restart_account_switch() {
    let fixture = Fixture::new();
    let a = fixture.account("switch-gate");
    let before = std::fs::read(path().unwrap()).ok();
    let permit = account::try_begin_antigravity_switch(&account::ANTIGRAVITY_SWITCH_GATE).unwrap();
    let result = bind(a.id, "source".into(), "node".into(), BTreeMap::new(), None).await;
    assert_eq!(result.err().as_deref(), Some("ANTIGRAVITY_SWITCH_BUSY"));
    assert_eq!(std::fs::read(path().unwrap()).ok(), before);
    drop(permit);
}

#[tokio::test]
async fn concurrent_clear_operations_preserve_both_platform_account_entries() {
    let fixture = Fixture::new();
    let a = fixture.account("parallel-a");
    let b = fixture.account("parallel-b");
    assert_ne!(a.id, b.id, "concurrency fixtures must be distinct accounts");
    let (a_result, b_result) = tokio::join!(clear(a.id.clone()), clear(b.id.clone()));
    a_result.unwrap();
    b_result.unwrap();
    let store = read().unwrap();
    assert!(store.targets.contains_key(&a.id));
    assert!(store.targets.contains_key(&b.id));
}

fn decrypted_store() -> serde_json::Value {
    let path = path().unwrap();
    let key = path.parent().unwrap().join("secure-account-storage.key");
    secure_account_storage::read_account_file_readonly(&path, &key).unwrap()
}

fn write_raw_store(value: &serde_json::Value) {
    let encrypted =
        secure_account_storage::serialize_account_file("antigravity-proxy-routes", value).unwrap();
    atomic_write::write_secret_string_atomic(&path().unwrap(), &encrypted).unwrap();
}

#[tokio::test]
async fn direct_binding_is_redacted_and_rejects_implicit_ports_or_orphan_passwords() {
    let fixture = Fixture::new();
    let a = fixture.account("direct");
    for (url, code) in [
        ("http://127.0.0.1", "ANTIGRAVITY_PROXY_DIRECT_INVALID"),
        (
            "http://:PRIVATE_PASSWORD@127.0.0.1:8080",
            "ANTIGRAVITY_PROXY_DIRECT_AUTH_INVALID",
        ),
        ("ftp://127.0.0.1:21", "ANTIGRAVITY_PROXY_DIRECT_INVALID"),
    ] {
        assert_eq!(
            bind_direct(a.id.clone(), url.into(), false)
                .await
                .unwrap_err(),
            code
        );
    }
    bind_direct(
        a.id.clone(),
        "socks5://fixture-user:PRIVATE_PASSWORD@127.0.0.1:18080".into(),
        false,
    )
    .await
    .unwrap();
    let stored = read().unwrap();
    assert_eq!(
        stored.targets[&a.id].direct.as_deref(),
        Some("socks5://fixture-user:PRIVATE_PASSWORD@127.0.0.1:18080")
    );
    assert!(stored.targets[&a.id].snapshot.is_none());
    let encrypted = std::fs::read_to_string(path().unwrap()).unwrap();
    for secret in ["PRIVATE_PASSWORD", "fixture-user", "127.0.0.1"] {
        assert!(!encrypted.contains(secret));
    }
    let response = get(a.id.clone()).await.unwrap();
    assert!(!response.legacy_bound);
    assert!(!response.disabled);
    let summary = response.binding.clone().unwrap();
    assert_eq!(summary["protocol"], "SOCKS5");
    assert_eq!(summary["server"], "127.0.0.1");
    assert_eq!(summary["port"], 18080);
    assert_eq!(summary["hasAuth"], true);
    let public = serde_json::to_string(&response).unwrap();
    for secret in ["PRIVATE_PASSWORD", "fixture-user", "socks5://"] {
        assert!(!public.contains(secret));
    }
    let route = load_route(&a.id).await.unwrap();
    assert_eq!(
        route.egress_proxy_url.as_deref(),
        Some("socks5://fixture-user:PRIVATE_PASSWORD@127.0.0.1:18080")
    );
    assert!(!route.egress_proxy_disabled);
    match launch_proxy(&a.id).await.unwrap() {
        LaunchProxy::Entry(port) => assert_ne!(port, 0),
        other => panic!("direct binding must use the stable entry: {other:?}"),
    }
}

#[tokio::test]
async fn explicit_direct_mode_is_distinct_from_following_the_global_proxy() {
    let fixture = Fixture::new();
    let a = fixture.account("modes");
    assert_eq!(launch_proxy(&a.id).await.unwrap(), LaunchProxy::Follow);
    assert!(!has_managed_binding(&a.id).await.unwrap());
    let disabled = set_mode(a.id.clone(), true).await.unwrap();
    assert!(disabled.disabled);
    assert_eq!(launch_proxy(&a.id).await.unwrap(), LaunchProxy::Direct);
    assert!(read().unwrap().targets[&a.id].disabled);
    // Forced direct differs from the global proxy: a no-restart switch must be refused.
    assert!(has_managed_binding(&a.id).await.unwrap());
    let follow = set_mode(a.id.clone(), false).await.unwrap();
    assert!(!follow.disabled);
    assert_eq!(launch_proxy(&a.id).await.unwrap(), LaunchProxy::Follow);
    assert!(!read().unwrap().targets[&a.id].disabled);
    assert!(!has_managed_binding(&a.id).await.unwrap());
}

#[tokio::test]
async fn forcing_direct_cannot_race_a_no_restart_account_switch() {
    let fixture = Fixture::new();
    let a = fixture.account("disable-gate");
    let permit = account::try_begin_antigravity_switch(&account::ANTIGRAVITY_SWITCH_GATE).unwrap();
    assert_eq!(
        set_mode(a.id.clone(), true).await.err().as_deref(),
        Some("ANTIGRAVITY_SWITCH_BUSY")
    );
    // Following the global proxy only relaxes the check and stays available.
    set_mode(a.id.clone(), false).await.unwrap();
    drop(permit);
}

#[tokio::test]
async fn direct_binding_survives_store_reload_as_version_two() {
    let fixture = Fixture::new();
    let a = fixture.account("reload");
    let input = "http://fixture-user:PRIVATE_PASSWORD@127.0.0.1:3128";
    bind_direct(a.id.clone(), input.into(), false)
        .await
        .unwrap();
    let reloaded = decrypted_store();
    assert_eq!(reloaded["version"], 2);
    let expected = super::super::codex_account_proxy::normalize_direct_proxy(input).unwrap();
    assert_eq!(reloaded["targets"][&a.id]["direct"], expected.as_str());
}

#[tokio::test]
async fn version_one_store_is_read_and_upgraded_on_the_next_write() {
    let fixture = Fixture::new();
    let a = fixture.account("v1-resource");
    let b = fixture.account("v1-writer");
    let raw = fixture.saved(&a.id, "source");
    let mut store = decrypted_store();
    store["version"] = 1.into();
    write_raw_store(&store);
    assert_eq!(
        read().unwrap().targets[&a.id].snapshot.as_deref(),
        Some(raw.as_str())
    );
    clear(b.id.clone()).await.unwrap();
    let upgraded = decrypted_store();
    assert_eq!(upgraded["version"], 2);
    assert_eq!(upgraded["targets"][&a.id]["snapshot"], raw.as_str());
    assert!(upgraded["targets"][&a.id].get("direct").is_none());
}

#[tokio::test]
async fn store_rejects_error_without_resource_and_mixed_exits() {
    let fixture = Fixture::new();
    let a = fixture.account("integrity");
    for setting in [
        serde_json::json!({"error": STALE, "revision": 1}),
        serde_json::json!({"direct": "http://127.0.0.1:8080", "disabled": true, "revision": 1}),
        serde_json::json!({"direct": "http://:secret@127.0.0.1:8080", "revision": 1}),
    ] {
        let mut targets = serde_json::Map::new();
        targets.insert(a.id.clone(), setting);
        write_raw_store(&serde_json::json!({"version": 2, "targets": targets}));
        assert_eq!(read().err().as_deref(), Some(STORAGE));
    }
}

#[test]
fn direct_exit_parsing_matrix() {
    for valid in [
        "http://u:p@h.invalid:8080",
        "socks5://u:p@h.invalid:1080",
        "socks5h://h.invalid:1080",
        "https://h.invalid:443",
        "http://h.invalid:80",
        "http://u:p@[::1]:8080",
        "http://u:p%40ss@h.invalid:8080",
        "http://u:@h.invalid:8080",
    ] {
        assert!(
            normalize_direct_exit(valid).is_ok(),
            "{valid} must be accepted"
        );
    }
    let long = format!("http://{}.invalid:8080", "a".repeat(8200));
    for (invalid, code) in [
        ("http://h.invalid", DIRECT_INVALID),
        ("http://h.invalid:", DIRECT_INVALID),
        ("http://h.invalid:0", DIRECT_INVALID),
        ("https://u:p@[::1]", DIRECT_INVALID),
        ("file:///etc/passwd", DIRECT_INVALID),
        ("http://h.invalid:8080/path", DIRECT_INVALID),
        ("http://h.invalid:8080/?q=1", DIRECT_INVALID),
        ("http://h.inva\u{7}lid:8080", DIRECT_INVALID),
        (long.as_str(), DIRECT_INVALID),
        ("http://:p@h.invalid:8080", DIRECT_AUTH_INVALID),
    ] {
        assert_eq!(
            normalize_direct_exit(invalid).err().as_deref(),
            Some(code),
            "{invalid}"
        );
    }
    // Default ports are elided by normalization but still summarized and re-validated.
    let normalized = normalize_direct_exit("https://h.invalid:443").unwrap();
    assert!(validate_stored_direct(&normalized).is_ok());
    assert_eq!(direct_summary(&normalized).unwrap()["port"], 443);
}

#[tokio::test]
async fn keep_password_reuses_saved_credentials_for_blank_fields() {
    let fixture = Fixture::new();
    let a = fixture.account("keep");
    bind_direct(
        a.id.clone(),
        "http://saved-user:SAVED%40PASS@127.0.0.1:3128".into(),
        false,
    )
    .await
    .unwrap();
    // No username: reuse both, while the address changes.
    bind_direct(a.id.clone(), "socks5://127.0.0.1:1080".into(), true)
        .await
        .unwrap();
    assert_eq!(
        read().unwrap().targets[&a.id].direct.as_deref(),
        Some("socks5://saved-user:SAVED%40PASS@127.0.0.1:1080")
    );
    // Username only (including `user:@host` with empty password): reuse just the password.
    bind_direct(
        a.id.clone(),
        "socks5://next-user:@127.0.0.1:1080".into(),
        true,
    )
    .await
    .unwrap();
    assert_eq!(
        read().unwrap().targets[&a.id].direct.as_deref(),
        Some("socks5://next-user:SAVED%40PASS@127.0.0.1:1080")
    );
    // Changing the host with keep_password=true must never carry saved credentials to another server.
    bind_direct(a.id.clone(), "socks5://other.invalid:1080".into(), true)
        .await
        .unwrap();
    assert_eq!(
        read().unwrap().targets[&a.id].direct.as_deref(),
        Some("socks5://other.invalid:1080")
    );
    // keep_password=false never merges: an explicit unauthenticated exit stays unauthenticated.
    bind_direct(
        a.id.clone(),
        "http://saved-user:SAVED%40PASS@127.0.0.1:3128".into(),
        false,
    )
    .await
    .unwrap();
    bind_direct(a.id.clone(), "socks5://127.0.0.1:1080".into(), false)
        .await
        .unwrap();
    assert_eq!(
        read().unwrap().targets[&a.id].direct.as_deref(),
        Some("socks5://127.0.0.1:1080")
    );
}

#[tokio::test]
async fn migrating_a_legacy_url_reuses_its_credentials_and_clears_the_account_field() {
    let fixture = Fixture::new();
    let mut a = fixture.account("legacy-migrate");
    a.egress_proxy_url = Some("socks5://legacy-user:LEGACY_SECRET@127.0.0.1:1080".into());
    account::save_account(&a).unwrap();
    assert!(get(a.id.clone()).await.unwrap().legacy_bound);
    bind_direct(a.id.clone(), "socks5://127.0.0.1:1081".into(), true)
        .await
        .unwrap();
    assert_eq!(
        read().unwrap().targets[&a.id].direct.as_deref(),
        Some("socks5://legacy-user:LEGACY_SECRET@127.0.0.1:1081")
    );
    assert_eq!(account::load_account(&a.id).unwrap().egress_proxy_url, None);
    // Any explicit mode also retires the legacy copy.
    let mut b = fixture.account("legacy-mode");
    b.egress_proxy_url = Some("http://127.0.0.1:8080".into());
    account::save_account(&b).unwrap();
    set_mode(b.id.clone(), true).await.unwrap();
    assert_eq!(account::load_account(&b.id).unwrap().egress_proxy_url, None);
}

#[test]
fn account_serialization_never_exposes_the_legacy_url_but_storage_keeps_it() {
    let fixture = Fixture::new();
    let mut a = fixture.account("serialize");
    a.egress_proxy_url = Some("http://user:TOPSECRET@127.0.0.1:8080".into());
    let public = serde_json::to_string(&a).unwrap();
    assert!(!public.contains("TOPSECRET"));
    assert!(!public.contains("egress_proxy_url"));
    account::save_account(&a).unwrap();
    assert_eq!(
        account::load_account(&a.id)
            .unwrap()
            .egress_proxy_url
            .as_deref(),
        Some("http://user:TOPSECRET@127.0.0.1:8080")
    );
}

#[test]
fn follow_projection_keeps_unified_proxy_fallback_open() {
    let follow = projection("follow", None, false);
    assert!(!follow.egress_proxy_disabled);
    assert!(follow.egress_proxy_url.is_none());

    let legacy = projection("legacy", Some("http://127.0.0.1:8080".into()), false);
    assert!(!legacy.egress_proxy_disabled);
    assert_eq!(
        legacy.egress_proxy_url.as_deref(),
        Some("http://127.0.0.1:8080")
    );

    let direct = projection("direct", None, true);
    assert!(direct.egress_proxy_disabled);
}

#[tokio::test]
async fn host_requests_follow_the_resolved_exit_and_fail_closed_when_stale() {
    let follow = Setting::default();
    let disabled = Setting {
        disabled: true,
        ..Default::default()
    };
    let direct = Setting {
        direct: Some("http://127.0.0.1:8080".into()),
        ..Default::default()
    };
    let resource = Setting {
        snapshot: Some("snapshot".into()),
        ..Default::default()
    };
    assert_eq!(host_route(None), HostRoute::Default);
    assert_eq!(host_route(Some(&follow)), HostRoute::Default);
    assert_eq!(host_route(Some(&disabled)), HostRoute::NoProxy);
    assert_eq!(host_route(Some(&direct)), HostRoute::Entry);
    assert_eq!(host_route(Some(&resource)), HostRoute::Entry);

    let fixture = Fixture::new();
    let a = fixture.account("host-stale");
    assert!(http_client(&a.id, 5).await.is_ok());
    fixture.saved(&a.id, "missing-source");
    assert_eq!(http_client(&a.id, 5).await.err().as_deref(), Some(STALE));
    let b = fixture.account("host-direct");
    let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_port = upstream.local_addr().unwrap().port();
    let target = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target_port = target.local_addr().unwrap().port();
    let (auth_tx, auth_rx) = tokio::sync::oneshot::channel::<String>();
    let (target_tx, target_rx) = tokio::sync::oneshot::channel::<String>();

    let target_task = tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut stream, _) = target.accept().await.unwrap();
        let mut buf = [0u8; 2048];
        let n = stream.read(&mut buf).await.unwrap();
        let _ = target_tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await
            .unwrap();
    });
    let upstream_task = tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut client_stream, _) = upstream.accept().await.unwrap();
        let mut req = Vec::new();
        let mut byte = [0u8; 1];
        while !req.ends_with(b"\r\n\r\n") && req.len() < 4096 {
            if client_stream.read_exact(&mut byte).await.is_err() {
                break;
            }
            req.push(byte[0]);
        }
        let req_text = String::from_utf8_lossy(&req).into_owned();
        let _ = auth_tx.send(req_text);
        let mut server_stream = tokio::net::TcpStream::connect(("127.0.0.1", target_port))
            .await
            .unwrap();
        client_stream
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await
            .unwrap();
        let _ = tokio::io::copy_bidirectional(&mut client_stream, &mut server_stream).await;
    });

    bind_direct(
        b.id.clone(),
        format!("http://proxy-user:TOPSECRET@127.0.0.1:{upstream_port}"),
        false,
    )
    .await
    .unwrap();
    let client = http_client(&b.id, 5).await.unwrap();
    let resp = client
        .get(format!("http://127.0.0.1:{target_port}/probe"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.text().await.unwrap(), "ok");
    let connect_req = auth_rx.await.unwrap();
    assert!(connect_req.contains("Proxy-Authorization: Basic "));
    assert!(!connect_req.contains("fixture-access"));
    assert!(!connect_req.contains("fixture-refresh"));
    let target_req = target_rx.await.unwrap();
    assert!(target_req.starts_with("GET /probe HTTP/1.1"));
    assert!(!target_req.contains("TOPSECRET"));
    assert!(!target_req.contains("fixture-access"));
    let _ = tokio::join!(upstream_task, target_task);
}
