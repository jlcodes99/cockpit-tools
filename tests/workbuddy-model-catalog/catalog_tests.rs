use crate::catalog_host::{fixture, install_fixture, FIXTURE_LOCK, STORE};

#[test]
fn production_save_changes_only_models_scope_and_compatibility_default() {
    let _guard = FIXTURE_LOCK.lock().unwrap();
    let (expected, source) = install_fixture();
    let latest = {
        let mut store = STORE.lock().unwrap();
        let current = store.accounts.get_mut(&expected.id).unwrap();
        current.account_name = Some("Latest name".into());
        current.egress_proxy_url = Some("http://latest-synthetic.invalid:3".into());
        current.quota_marker = 77;
        current.clone()
    };
    let result = save_workbuddy_provider_model_catalog(
        &expected,
        &source,
        vec!["actual-a".into(), "actual-b".into()],
    )
    .unwrap();
    let mut wanted = latest;
    wanted.api_model_catalog = vec![
        "actual-a".into(),
        "actual-b".into(),
        "workbuddy-default".into(),
    ];
    wanted.workbuddy_model_catalog_scope = Some(workbuddy_model_catalog_scope(&source));
    assert_eq!(result, wanted);
    let store = STORE.lock().unwrap();
    assert_eq!(store.accounts[&expected.id], wanted);
    assert_eq!(store.writes, 1);
}

#[test]
fn production_save_repeated_refresh_does_not_duplicate_compatibility_default() {
    let _guard = FIXTURE_LOCK.lock().unwrap();
    let (before, source) = install_fixture();
    let first = save_workbuddy_provider_model_catalog(
        &before,
        &source,
        vec!["actual-a".into(), "workbuddy-default".into()],
    )
    .unwrap();
    let second = save_workbuddy_provider_model_catalog(
        &first,
        &source,
        vec!["actual-b".into(), "workbuddy-default".into()],
    )
    .unwrap();
    assert_eq!(second.api_model_catalog, ["actual-b", "workbuddy-default"]);
    assert_eq!(
        workbuddy_default_request_model(&second).as_deref(),
        Some("actual-b")
    );
    assert_eq!(STORE.lock().unwrap().writes, 2);
}

#[test]
fn production_save_rejects_stale_catalog_deleted_account_or_deleted_source() {
    let _guard = FIXTURE_LOCK.lock().unwrap();
    for case in 0..3 {
        let (before, source) = install_fixture();
        {
            let mut store = STORE.lock().unwrap();
            match case {
                0 => {
                    store
                        .accounts
                        .get_mut(&before.id)
                        .unwrap()
                        .api_model_catalog = vec!["manual-wins".into()]
                }
                1 => {
                    store.accounts.remove(&before.id);
                }
                _ => {
                    store.sources.remove(&source.id);
                }
            }
        }
        let error =
            save_workbuddy_provider_model_catalog(&before, &source, vec!["network-result".into()])
                .unwrap_err();
        assert_eq!(error, "WORKBUDDY_MODEL_CATALOG_ACCOUNT_CHANGED");
        let store = STORE.lock().unwrap();
        assert_eq!(store.writes, 0);
        if case == 0 {
            assert_eq!(
                store.accounts[&before.id].api_model_catalog,
                ["manual-wins"]
            );
        }
        if case == 1 {
            assert!(!store.accounts.contains_key(&before.id));
        }
    }
}

#[test]
fn production_save_rejects_empty_response_and_storage_failure_without_writes() {
    let _guard = FIXTURE_LOCK.lock().unwrap();
    let (before, source) = install_fixture();
    assert_eq!(
        save_workbuddy_provider_model_catalog(&before, &source, Vec::new()).unwrap_err(),
        "WORKBUDDY_MODEL_CATALOG_EMPTY"
    );
    STORE.lock().unwrap().reject_save = true;
    assert_eq!(
        save_workbuddy_provider_model_catalog(&before, &source, vec!["actual-model".into()])
            .unwrap_err(),
        "SYNTHETIC_SAVE_REJECTED"
    );
    let store = STORE.lock().unwrap();
    assert_eq!(store.accounts[&before.id], before);
    assert_eq!(store.writes, 0);
}

#[test]
fn production_cas_rejects_each_changed_binding_credential_and_tenant_field() {
    let (expected, source) = fixture();
    assert!(workbuddy_model_catalog_refresh_is_current(
        &expected, &expected, &source, &source
    ));
    for case in 0..6 {
        let mut changed = expected.clone();
        match case {
            0 => changed.api_key_auth = false,
            1 => changed.api_credential_kind = Some("ordinary-api-key".into()),
            2 => changed.api_credential_ref = Some("other-source".into()),
            3 => changed.api_base_url = Some("https://synthetic.invalid/v1".into()),
            4 => changed.token_generation += 1,
            _ => changed.api_model_catalog = vec!["manual-change".into()],
        }
        assert!(
            !workbuddy_model_catalog_refresh_is_current(&expected, &changed, &source, &source),
            "account case={case}"
        );
    }
    for case in 0..5 {
        let mut latest = source.clone();
        match case {
            0 => latest.id = "other-source".into(),
            1 => latest.access_token = "synthetic-rotated-token".into(),
            2 => latest.uid = Some("other-user".into()),
            3 => latest.enterprise_id = Some("other-team".into()),
            _ => latest.domain = Some("other-domain".into()),
        }
        assert!(
            !workbuddy_model_catalog_refresh_is_current(&expected, &expected, &source, &latest),
            "source case={case}"
        );
    }
}

#[test]
fn production_save_rejects_enterprise_change_after_fetch() {
    let _guard = FIXTURE_LOCK.lock().unwrap();
    let (before, source) = install_fixture();
    STORE
        .lock()
        .unwrap()
        .sources
        .get_mut(&source.id)
        .unwrap()
        .enterprise_id = Some("other-team".into());
    assert_eq!(
        save_workbuddy_provider_model_catalog(&before, &source, vec!["old-tenant-model".into()])
            .unwrap_err(),
        "WORKBUDDY_MODEL_CATALOG_ACCOUNT_CHANGED"
    );
    assert_eq!(STORE.lock().unwrap().writes, 0);
}

#[test]
fn production_scope_is_token_independent_but_identity_and_tenant_bound() {
    let (mut account, source) = fixture();
    let original = workbuddy_model_catalog_scope(&source);
    account.workbuddy_model_catalog_scope = Some(original.clone());
    let mut rotated = source.clone();
    rotated.access_token = "synthetic-rotated-token".into();
    assert_eq!(workbuddy_model_catalog_scope(&rotated), original);
    assert!(workbuddy_model_catalog_scope_matches(&account, &rotated));
    for case in 0..4 {
        let mut changed = source.clone();
        match case {
            0 => changed.id = "other-source".into(),
            1 => changed.uid = Some("other-user".into()),
            2 => changed.enterprise_id = Some("other-team".into()),
            _ => changed.domain = Some("other-domain".into()),
        }
        assert!(
            !workbuddy_model_catalog_scope_matches(&account, &changed),
            "case={case}"
        );
    }
    let mut personal = source.clone();
    personal.enterprise_id = None;
    let personal_scope = workbuddy_model_catalog_scope(&personal);
    personal.enterprise_id = Some("   ".into());
    assert_eq!(workbuddy_model_catalog_scope(&personal), personal_scope);
    let mut padded = source.clone();
    padded.enterprise_id = Some(" team-one ".into());
    assert_eq!(workbuddy_model_catalog_scope(&padded), original);
}

#[test]
fn production_hide_stale_catalog_is_a_read_only_projection() {
    let _guard = FIXTURE_LOCK.lock().unwrap();
    for remove_source in [false, true] {
        let (mut account, source) = install_fixture();
        account.api_model_catalog = vec!["tenant-private-model".into(), "workbuddy-default".into()];
        account.workbuddy_model_catalog_scope = Some(workbuddy_model_catalog_scope(&source));
        STORE
            .lock()
            .unwrap()
            .accounts
            .insert(account.id.clone(), account.clone());
        {
            let mut store = STORE.lock().unwrap();
            if remove_source {
                store.sources.remove(&source.id);
            } else {
                store.sources.get_mut(&source.id).unwrap().enterprise_id =
                    Some("other-team".into());
            }
        }
        let durable = account.clone();
        hide_stale_workbuddy_model_catalog(&mut account);
        assert!(account.api_model_catalog.is_empty());
        assert!(account.api_model_mappings.is_empty());
        assert_eq!(STORE.lock().unwrap().accounts[&durable.id], durable);
        assert_eq!(STORE.lock().unwrap().writes, 0);
    }
}

#[test]
fn production_route_scope_pin_rejects_switched_tenant_even_after_catalog_refresh() {
    let (mut account, mut source) = fixture();
    let scope_a = workbuddy_model_catalog_scope(&source);
    account.workbuddy_model_catalog_scope = Some(scope_a.clone());
    assert!(workbuddy_route_scope_matches(
        &account,
        &source,
        Some(&scope_a)
    ));
    source.access_token = "synthetic-rotated-token".into();
    assert!(workbuddy_route_scope_matches(
        &account,
        &source,
        Some(&scope_a)
    ));
    source.enterprise_id = Some("team-two".into());
    let scope_b = workbuddy_model_catalog_scope(&source);
    account.workbuddy_model_catalog_scope = Some(scope_b.clone());
    assert!(!workbuddy_route_scope_matches(
        &account,
        &source,
        Some(&scope_a)
    ));
    assert!(workbuddy_route_scope_matches(
        &account,
        &source,
        Some(&scope_b)
    ));
    assert!(workbuddy_route_scope_matches(&account, &source, None));
    account.workbuddy_model_catalog_scope = None;
    assert!(workbuddy_route_scope_matches(&account, &source, None));
    assert!(!workbuddy_route_scope_matches(
        &account,
        &source,
        Some(&scope_a)
    ));
}

#[test]
fn production_legacy_scope_and_fallback_default_remain_compatible() {
    let (mut account, source) = fixture();
    assert!(workbuddy_model_catalog_scope_matches(&account, &source));
    assert_eq!(
        workbuddy_default_request_model(&account).as_deref(),
        Some("workbuddy-default")
    );
    account.api_model_catalog = vec![
        "workbuddy-default".into(),
        "real-default".into(),
        "second".into(),
    ];
    assert_eq!(
        workbuddy_default_request_model(&account).as_deref(),
        Some("real-default")
    );
    account.api_model_catalog.clear();
    assert!(workbuddy_default_request_model(&account).is_none());
}
