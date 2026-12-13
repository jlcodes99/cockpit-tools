use super::*;

#[test]
fn an_invalid_country_only_blocks_its_own_account() {
    let policies = BTreeMap::from([
        ("broken".into(), "invalid".into()),
        ("other".into(), "JP".into()),
    ]);
    assert_eq!(
        selected_policy(policies.clone(), "broken").err().unwrap(),
        "PROXY_COUNTRY_INVALID"
    );
    assert_eq!(
        selected_policy(policies.clone(), "other")
            .unwrap()
            .expected_country
            .as_deref(),
        Some("JP")
    );
    assert_eq!(
        selected_policy(policies, "unset").unwrap().expected_country,
        None
    );
}

#[test]
fn resetting_damaged_policies_keeps_a_copy_and_can_be_retried() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("codex-proxy-country.json");
    let damaged = b"invalid policy snapshot";
    std::fs::write(&path, damaged).unwrap();
    assert_eq!(read_policies(&path).unwrap_err(), DAMAGED);
    assert!(backup_damaged_policies(&path).unwrap());
    assert!(!path.exists());
    assert!(read_policies(&path).unwrap().is_empty());
    assert!(!backup_damaged_policies(&path).unwrap());
    let files: Vec<_> = std::fs::read_dir(directory.path())
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(files.len(), 1);
    assert_eq!(std::fs::read(files[0].path()).unwrap(), damaged);
}

#[tokio::test]
async fn unrelated_env_content_does_not_invalidate_a_direct_route() {
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path();
    let proxy = CodexLaunchProxy::Direct;
    let (_, initial) = current_route("__client__", home, &proxy, Some("JP"))
        .await
        .unwrap();
    std::fs::write(home.join(".env"), "WORKSPACE=C:\\work\\\n").unwrap();
    std::fs::write(home.join("codex-proxy-sources.json"), "unrelated change").unwrap();
    let (_, unchanged) = current_route("__client__", home, &proxy, Some("JP"))
        .await
        .unwrap();
    assert_eq!(initial.signature, unchanged.signature);
    let (_, changed) = current_route("__client__", home, &proxy, Some("DE"))
        .await
        .unwrap();
    assert_ne!(initial.signature, changed.signature);
}

#[test]
fn a_node_change_invalidates_country_evidence_even_on_the_same_local_port() {
    let endpoint = Some("http://127.0.0.1:41001");
    let original = (Some("http://old.invalid:8000".into()), false, false);
    let updated = (Some("http://new.invalid:8000".into()), false, false);
    let before = country_route_signature(Some("JP"), endpoint, None, Some(&original)).unwrap();
    let after = country_route_signature(Some("JP"), endpoint, None, Some(&updated)).unwrap();
    assert_ne!(before, after);
}

#[test]
fn switch_country_preflight_only_matches_the_same_account_profile_and_route() {
    let home = Path::new("profile-a");
    let route = |country: &str, port| CheckedRoute {
        proxy: CodexLaunchProxy::Managed(port),
        signature: country_route_signature(Some(country), None, None, None).unwrap(),
    };
    let initial = route("JP", 41001);
    let mut receipt = RecordedCheck {
        result: CountryCheck {
            account_id: "account-a".into(),
            check_id: "switch".into(),
            scope: "launch".into(),
            expected_country: Some("JP".into()),
            actual_country: Some("JP".into()),
            status: "passed".into(),
            checked_at: 0,
            elapsed_ms: 0,
            source: "account".into(),
            reason: None,
            stale: false,
        },
        route: Some(initial.clone()),
        home: home.into(),
    };
    assert!(receipt.matches_preflight("account-a", home, &initial));
    assert!(!receipt.matches_preflight("account-b", home, &initial));
    assert!(!receipt.matches_preflight("account-a", Path::new("profile-b"), &initial));
    assert!(!receipt.matches_preflight("account-a", home, &route("DE", 41001)));
    assert!(!receipt.matches_preflight("account-a", home, &route("JP", 41002)));
    receipt.result.scope = "manual".into();
    assert!(!receipt.matches_preflight("account-a", home, &initial));
    receipt.result.scope = "launch".into();
    receipt.result.status = "blocked".into();
    assert!(!receipt.matches_preflight("account-a", home, &initial));
}
