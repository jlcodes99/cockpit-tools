use super::super::{
    antigravity_proxy_env as env, live, persist_provider_entry, read_t3_settings_json,
    save_persisted_bindings, write_t3_settings_json,
};
use super::*;
use serde_json::{json, Value};

fn pairs(port: u16) -> Vec<(String, String)> {
    managed_overrides(&process::CodexLaunchProxy::Managed(port))
        .unwrap()
        .unwrap()
}

fn entry() -> serde_json::Map<String, Value> {
    json!({"driver": "codex", "enabled": true})
        .as_object()
        .unwrap()
        .clone()
}

fn row(id: &str, account: Option<&str>) -> super::super::T3CodeProviderInstanceView {
    serde_json::from_value(json!({
        "instanceId": id, "driver": "codex", "displayName": id,
        "enabled": true, "isBuiltinDefault": id == "codex",
        "boundAccountId": account, "boundIsApiService": account == Some("__api_service__"),
        "windows": []
    }))
    .unwrap()
}

fn value<'a>(entry: &'a serde_json::Map<String, Value>, key: &str) -> &'a Value {
    &entry["environment"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == key)
        .unwrap()["value"]
}

#[test]
fn injects_codex_http_proxy_and_loopback_bypass() {
    let mut entry = entry();
    assert!(env::project(&mut entry, Some(&pairs(12345)), None)
        .unwrap()
        .is_some());
    for key in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        assert_eq!(value(&entry, key), "http://127.0.0.1:12345");
    }
    for key in ["NO_PROXY", "no_proxy"] {
        let bypass = value(&entry, key)
            .as_str()
            .unwrap()
            .split(',')
            .collect::<Vec<_>>();
        for local in ["127.0.0.1", "127.0.0.0/8", "localhost", "::1", "::1/128"] {
            assert!(bypass.contains(&local));
        }
    }
}

#[test]
fn refreshes_port_and_is_idempotent() {
    let mut entry = entry();
    let state = env::project(&mut entry, Some(&pairs(12345)), None)
        .unwrap()
        .unwrap();
    let state = env::project(&mut entry, Some(&pairs(23456)), Some(&state))
        .unwrap()
        .unwrap();
    let once = entry.clone();
    let updated = env::project(&mut entry, Some(&pairs(23456)), Some(&state))
        .unwrap()
        .unwrap();
    assert_eq!(entry, once);
    assert_eq!(
        serde_json::to_value(state).unwrap(),
        serde_json::to_value(updated).unwrap()
    );
    assert_eq!(value(&entry, "HTTPS_PROXY"), "http://127.0.0.1:23456");
    assert_eq!(entry["environment"].as_array().unwrap().len(), 8);
}

#[test]
fn preserves_existing_codex_fields_and_custom_environment() {
    let mut entry = json!({
        "driver": "codex", "enabled": false, "launchArgs": ["--verbose"],
        "customModels": [{"id": "custom"}], "futureField": {"keep": true},
        "config": {"binaryPath": "/custom/codex", "homePath": "/custom/home",
            "shadowHomePath": "/custom/shadow", "setupMode": "existing"},
        "environment": [{"name": "CUSTOM", "value": "keep", "sensitive": true},
            {"name": "SECRET", "value": {"source": "vault", "key": "private"}}]
    })
    .as_object()
    .unwrap()
    .clone();
    let original = entry.clone();
    let state = env::project(&mut entry, Some(&pairs(12345)), None)
        .unwrap()
        .unwrap();
    for (key, value) in &original {
        if key != "environment" {
            assert_eq!(&entry[key], value);
        }
    }
    assert_eq!(
        &entry["environment"].as_array().unwrap()[..2],
        original["environment"].as_array().unwrap()
    );
    env::project(&mut entry, None, Some(&state)).unwrap();
    assert_eq!(entry, original);
}

#[test]
fn disable_or_unlink_restores_original_proxy_rows() {
    let mut entry = json!({"driver": "codex", "environment": [
        {"name": "CUSTOM", "value": "keep"},
        {"name": "HTTPS_PROXY", "value": "http://user-proxy:8080"},
        {"name": "NO_PROXY", "value": "internal.example"}
    ]})
    .as_object()
    .unwrap()
    .clone();
    let original = entry.clone();
    let state = env::project(&mut entry, Some(&pairs(12345)), None)
        .unwrap()
        .unwrap();
    let state = env::project(&mut entry, Some(&pairs(23456)), Some(&state))
        .unwrap()
        .unwrap();
    assert!(env::project(&mut entry, None, Some(&state))
        .unwrap()
        .is_none());
    assert_eq!(entry, original);
    // Interrupted publication can replay cleanup safely.
    env::project(&mut entry, None, Some(&state)).unwrap();
    assert_eq!(entry, original);
}

#[test]
fn cleanup_preserves_user_changes_made_after_injection() {
    let mut entry = entry();
    let state = env::project(&mut entry, Some(&pairs(12345)), None)
        .unwrap()
        .unwrap();
    let rows = entry["environment"].as_array_mut().unwrap();
    rows.iter_mut()
        .find(|item| item["name"] == "HTTPS_PROXY")
        .unwrap()["value"] = json!("http://new-user-proxy:8080");
    rows.push(json!({"name": "CUSTOM", "value": "new"}));
    env::project(&mut entry, None, Some(&state)).unwrap();
    assert_eq!(value(&entry, "HTTPS_PROXY"), "http://new-user-proxy:8080");
    assert_eq!(value(&entry, "CUSTOM"), "new");
    assert_eq!(entry["environment"].as_array().unwrap().len(), 2);
}

#[test]
fn cleanup_removes_new_environment_but_keeps_unmanaged_environment() {
    let mut entry = entry();
    let original = entry.clone();
    let state = env::project(&mut entry, Some(&pairs(12345)), None)
        .unwrap()
        .unwrap();
    env::project(&mut entry, None, Some(&state)).unwrap();
    assert_eq!(entry, original);
    entry.insert(
        "environment".into(),
        json!([{"name": "HTTPS_PROXY", "value": "user"}]),
    );
    let original = entry.clone();
    env::project(&mut entry, None, None).unwrap();
    assert_eq!(entry, original);
}

#[test]
fn only_managed_nonzero_ports_are_exported() {
    for proxy in [
        process::CodexLaunchProxy::Inherit,
        process::CodexLaunchProxy::Direct,
        process::CodexLaunchProxy::ClientDefaults,
    ] {
        assert!(managed_overrides(&proxy).unwrap().is_none());
    }
    assert!(managed_overrides(&process::CodexLaunchProxy::Managed(0)).is_err());
}

#[test]
fn implicit_default_and_explicit_instances_follow_their_detected_accounts() {
    let rows = [
        row("codex", Some("__api_service__")),
        row("codex-work", Some("codex_work")),
    ];
    let bindings =
        reconcile_bindings(&PersistedBindingsMap::new(), &rows, &HashSet::new()).unwrap();
    assert_eq!(bindings["codex"].account_id, "__api_service__");
    assert_eq!(bindings["codex-work"].account_id, "codex_work");
    assert_eq!(bindings.len(), 2);
}

#[test]
fn explicitly_unlinked_default_is_not_readopted() {
    let mut saved = PersistedBindingsMap::new();
    saved.insert(
        "codex".into(),
        PersistedProviderBinding {
            driver: DRIVER_CODEX.into(),
            unlinked: true,
            ..Default::default()
        },
    );
    assert!(reconcile_bindings(
        &saved,
        &[row("codex", Some("__api_service__"))],
        &HashSet::new()
    )
    .unwrap()
    .is_empty());
}

#[test]
fn missing_account_only_cleans_previously_owned_bindings() {
    let mut saved = PersistedBindingsMap::new();
    saved.insert(
        "codex-work".into(),
        PersistedProviderBinding {
            driver: DRIVER_CODEX.into(),
            account_id: "old".into(),
            proxy_environment: Some("sealed-state".into()),
            ..Default::default()
        },
    );
    let bindings = reconcile_bindings(
        &saved,
        &[row("codex", None), row("codex-work", None)],
        &HashSet::new(),
    )
    .unwrap();
    assert!(!bindings.contains_key("codex"));
    assert!(bindings["codex-work"].account_id.is_empty());
    assert_eq!(
        bindings["codex-work"].proxy_environment.as_deref(),
        Some("sealed-state")
    );
}

#[test]
fn uses_shared_codex_ownership_transactions_and_write_reservation() {
    assert!(antigravity_proxy::supports("codex"));
    assert!(!antigravity_proxy::supports("claudeAgent"));
    let dir = tempfile::tempdir().unwrap();
    let first = reserve_provider_write(dir.path()).unwrap();
    assert!(reserve_provider_write(dir.path()).is_err());
    drop(first);
    assert!(reserve_provider_write(dir.path()).is_ok());
}

#[tokio::test]
async fn launch_waits_for_its_instance_without_blocking_another_instance() {
    let root = tempfile::tempdir().unwrap();
    let state_dir = root.path().join("userdata");
    let sync = reserve_launch_or_sync(&state_dir).await.unwrap();
    let launch = reserve_launch_or_sync(&state_dir);
    tokio::pin!(launch);
    tokio::select! {
        biased;
        _ = &mut launch => panic!("launch must wait for the active synchronization"),
        _ = std::future::ready(()) => {}
    }
    let other_dir = root.path().join("other");
    let _other = tokio::time::timeout(Duration::from_secs(1), reserve_launch_or_sync(&other_dir))
        .await
        .expect("an unrelated instance must be able to launch")
        .unwrap();
    drop(sync);
    let _launch = tokio::time::timeout(Duration::from_secs(1), launch)
        .await
        .expect("launch must resume after synchronization releases the instance")
        .unwrap();
}

#[tokio::test]
async fn background_sync_waits_until_launch_releases_the_instance() {
    let root = tempfile::tempdir().unwrap();
    let state_dir = root.path().join("userdata");
    let launch = reserve_launch_or_sync(&state_dir).await.unwrap();
    let sync = sync_in_background("__default__", &state_dir);
    tokio::pin!(sync);
    tokio::select! {
        biased;
        _ = &mut sync => panic!("background sync must wait while the instance is launching"),
        _ = std::future::ready(()) => {}
    }
    drop(launch);
    tokio::time::timeout(Duration::from_secs(1), sync)
        .await
        .expect("background sync must resume after launch releases the instance")
        .unwrap();
}

#[test]
fn persists_only_target_entry_with_backup_and_binding_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let original = json!({"theme": "dark", "providerInstances": {
        "codex": {"driver": "codex", "enabled": false, "config": {"binaryPath": "custom"}},
        "claudeAgent": {"driver": "claudeAgent", "environment": [{"name": "CUSTOM", "value": "keep"}]}
    }});
    write_t3_settings_json(dir.path(), &original).unwrap();
    let mut projected = original["providerInstances"]["codex"]
        .as_object()
        .unwrap()
        .clone();
    env::project(&mut projected, Some(&pairs(12345)), None).unwrap();
    let projected = live::with_generation(Value::Object(projected), "test-generation").unwrap();
    let binding = PersistedProviderBinding {
        driver: DRIVER_CODEX.into(),
        account_id: "__api_service__".into(),
        ..Default::default()
    };
    // No crypto fixture is needed for the atomic writer/metadata contract. Snapshot
    // projection/serialization/restoration is exercised separately above.
    persist_provider_entry(dir.path(), "codex", projected.clone(), Some(binding)).unwrap();
    let settings = read_t3_settings_json(dir.path()).unwrap();
    assert_eq!(settings["theme"], original["theme"]);
    assert_eq!(
        settings["providerInstances"]["claudeAgent"],
        original["providerInstances"]["claudeAgent"]
    );
    assert_eq!(settings["providerInstances"]["codex"], projected);
    assert!(live::has_generation(&projected, "test-generation"));
    let backup: Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("settings.json.bak")).unwrap())
            .unwrap();
    assert_eq!(backup, original);
    let bindings = antigravity_proxy::checked_bindings(dir.path()).unwrap();
    assert_eq!(bindings["codex"].account_id, "__api_service__");
}

#[test]
fn rejects_corrupt_ownership_metadata_instead_of_overwriting_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("t3code_cockpit_bindings.json"), "not json").unwrap();
    assert!(antigravity_proxy::checked_bindings(dir.path()).is_err());
    let mut saved = PersistedBindingsMap::new();
    saved.insert(
        "codex".into(),
        PersistedProviderBinding {
            driver: DRIVER_CODEX.into(),
            ..Default::default()
        },
    );
    // The checked shared writer refuses to read malformed metadata before staging.
    assert!(persist_provider_entry(
        dir.path(),
        "codex",
        json!({"driver": "codex"}),
        saved.remove("codex")
    )
    .is_err());
    assert!(!dir.path().join("settings.json").exists());
}

#[test]
fn unlinked_codex_binding_is_recorded_without_proxy_state() {
    let dir = tempfile::tempdir().unwrap();
    let mut saved = PersistedBindingsMap::new();
    saved.insert(
        "codex".into(),
        PersistedProviderBinding {
            driver: DRIVER_CODEX.into(),
            unlinked: true,
            ..Default::default()
        },
    );
    save_persisted_bindings(dir.path(), &saved).unwrap();
    let saved = antigravity_proxy::checked_bindings(dir.path()).unwrap();
    assert!(saved["codex"].unlinked);
    assert!(saved["codex"].proxy_environment.is_none());
    assert!(saved["codex"].proxy_environment_recovery.is_empty());
}

#[test]
fn unresolved_existing_account_fails_closed_instead_of_removing_proxy() {
    let mut saved = PersistedBindingsMap::new();
    saved.insert(
        "codex".into(),
        PersistedProviderBinding {
            driver: DRIVER_CODEX.into(),
            account_id: "known-account".into(),
            proxy_environment: Some("sealed-state".into()),
            ..Default::default()
        },
    );
    let known = HashSet::from(["known-account".to_owned()]);
    assert!(reconcile_bindings(&saved, &[row("codex", None)], &known).is_err());
    assert_eq!(
        saved["codex"].proxy_environment.as_deref(),
        Some("sealed-state")
    );
}

#[test]
fn implicit_codex_switch_checks_exact_fallback_without_overwriting_manual_changes() {
    let dir = tempfile::tempdir().unwrap();
    let fallback = json!({"driver": "codex", "enabled": true, "config": {}});
    assert!(antigravity_proxy::ensure_entry_unchanged(dir.path(), "codex", &fallback).is_ok());
    assert!(
        antigravity_proxy::ensure_entry_unchanged(dir.path(), "other-codex", &fallback).is_err()
    );
    write_t3_settings_json(
        dir.path(),
        &json!({"providerInstances": {"codex": {"driver": "codex", "enabled": false}}}),
    )
    .unwrap();
    assert!(antigravity_proxy::ensure_entry_unchanged(dir.path(), "codex", &fallback).is_err());
}
