use super::*;

fn project(
    state: State,
    current: Option<String>,
    account: &str,
    proxy: CodexLaunchProxy,
) -> (State, Option<String>) {
    transition_with_env(state, current, account, &proxy, None).unwrap()
}

#[test]
fn saved_client_proxy_is_applied_only_to_the_intended_account() {
    let original = "HTTPS_PROXY=http://original.invalid:7890\nKEEP=value\n";
    let (state, active) = transition_with_env(
        State::default(),
        Some(original.into()),
        "a",
        &CodexLaunchProxy::ClientDefaults,
        Some("HTTPS_PROXY=http://saved.invalid:8080\nNO_PROXY=localhost"),
    ).unwrap();
    let active_text = active.as_deref().unwrap();
    assert!(active_text.contains("KEEP=value"));
    let variables = parse_proxy_variables(active_text).unwrap();
    assert_eq!(variables["https_proxy"], "http://saved.invalid:8080");
    assert_eq!(variables["no_proxy"], "localhost");

    let (_, restored) = project(state, active, "b", CodexLaunchProxy::Inherit);
    assert_eq!(restored.as_deref(), Some(original));
}

#[test]
fn changed_managed_block_is_rebuilt_and_other_edits_are_kept() {
    let original = "HTTPS_PROXY=http://client.invalid:7890\nKEEP=before";
    let (state, projected) = project(
        State::default(),
        Some(original.into()),
        "a",
        CodexLaunchProxy::Managed(41001),
    );
    let changed = projected
        .unwrap()
        .replace(":41001", ":41002")
        .replace("KEEP=before", "KEEP=after")
        .replace(END, &format!("NEW=value\n{END}"))
        .replace('\n', "\r\n");
    let (state, rebuilt) = project(state, Some(changed), "a", CodexLaunchProxy::Managed(41003));
    let rebuilt_text = rebuilt.as_deref().unwrap();
    let variables = parse_proxy_variables(rebuilt_text).unwrap();
    assert_eq!(variables["https_proxy"], "http://127.0.0.1:41003");
    assert_eq!(rebuilt_text.matches(BEGIN).count(), 1);
    assert!(rebuilt_text.contains("KEEP=after\r\nNEW=value\r\n"));

    let (_, restored) = project(state, rebuilt, "a", CodexLaunchProxy::ClientDefaults);
    let restored = restored.unwrap();
    assert_eq!(
        parse_proxy_variables(&restored).unwrap()["https_proxy"],
        "http://client.invalid:7890"
    );
    assert!(restored.contains("KEEP=after\r\nNEW=value\r\n"));
}

#[test]
fn removed_or_replaced_env_is_the_new_client_baseline() {
    for reset in [
        None,
        Some("HTTPS_PROXY=http://new.invalid:8080\nKEEP=new".to_owned()),
    ] {
        let (state, _) = project(
            State::default(),
            Some("HTTPS_PROXY=http://old.invalid:7890\nKEEP=old".into()),
            "a",
            CodexLaunchProxy::Managed(41001),
        );
        let (state, rebuilt) = project(state, reset.clone(), "a", CodexLaunchProxy::Direct);
        assert_eq!(
            parse_proxy_variables(rebuilt.as_deref().unwrap()).unwrap()["no_proxy"],
            "*"
        );
        let (_, restored) = project(state, rebuilt, "a", CodexLaunchProxy::ClientDefaults);
        assert_eq!(restored, reset);
    }
}

#[test]
fn orphaned_marker_block_does_not_leave_a_stale_local_proxy() {
    let document = format!(
        "TOKEN='first\n{BEGIN}\nhttps_proxy=inside-token\n{END}\nlast'\n{BEGIN}\nHTTPS_PROXY=http://127.0.0.1:41001\nKEEP=value\n{END}\n"
    );
    let (_, restored) = project(
        State::default(),
        Some(document),
        "a",
        CodexLaunchProxy::ClientDefaults,
    );
    let restored = restored.unwrap();
    assert!(parse_proxy_variables(&restored).unwrap().is_empty());
    assert!(restored.contains(&format!(
        "TOKEN='first\n{BEGIN}\nhttps_proxy=inside-token\n{END}\nlast'"
    )));
    assert!(restored.contains("KEEP=value"));
}

#[test]
fn text_appended_after_an_intact_block_stays_on_its_own_line() {
    let (state, projected) = project(
        State::default(),
        Some("KEEP=value".into()),
        "a",
        CodexLaunchProxy::Managed(41001),
    );
    let projected = projected.unwrap();
    let edited = format!("{projected}NEW=value\n");
    let (_, restored) = project(
        state,
        Some(edited.clone()),
        "a",
        CodexLaunchProxy::ClientDefaults,
    );
    assert_eq!(restored.as_deref(), Some("KEEP=value\nNEW=value\n"));
    assert_eq!(
        proxy_assignments(Some(&edited)).unwrap(),
        proxy_assignments(Some(&projected)).unwrap()
    );
    let changed = edited.replace(":41001", ":41002");
    assert_ne!(
        proxy_assignments(Some(&changed)).unwrap(),
        proxy_assignments(Some(&projected)).unwrap()
    );
}

#[test]
fn deleted_markers_and_new_client_proxy_values_are_reconciled() {
    let original = "HTTPS_PROXY=http://original.invalid:7890\nNO_PROXY=localhost\nKEEP=value";
    let (state, projected) = project(
        State::default(),
        Some(original.into()),
        "a",
        CodexLaunchProxy::Managed(41001),
    );
    let projected = projected.unwrap();
    let unmarked = projected
        .replace(&format!("{BEGIN}\n"), "")
        .replace(&format!("{END}\n"), "");
    let (_, restored) = project(
        state.clone(),
        Some(unmarked),
        "a",
        CodexLaunchProxy::ClientDefaults,
    );
    let restored = restored.unwrap();
    assert_eq!(
        parse_proxy_variables(&restored).unwrap()["https_proxy"],
        "http://original.invalid:7890"
    );

    let edited = format!("{projected}https_proxy=http://new.invalid:8080\n");
    let (_, restored) = project(state, Some(edited), "a", CodexLaunchProxy::ClientDefaults);
    let variables = parse_proxy_variables(restored.as_deref().unwrap()).unwrap();
    assert_eq!(variables["https_proxy"], "http://new.invalid:8080");
    assert_eq!(variables["no_proxy"], "localhost");
}

#[test]
fn interrupted_switch_keeps_new_edits_with_their_own_account() {
    let a = "HTTPS_PROXY=http://a.invalid:8000\nKEEP=before";
    let b = "HTTPS_PROXY=http://b.invalid:9000\n";
    let (mut before_state, before) = project(
        State::default(),
        Some(a.to_owned()),
        "a",
        CodexLaunchProxy::ClientDefaults,
    );
    before_state.defaults.insert("b".into(), Some(b.to_owned()));
    let previous = PreviousOwnership {
        account: before_state.last_account.clone(),
        active: before_state.active.clone(),
    };
    let (mut pending_state, after) =
        project(before_state, before.clone(), "b", CodexLaunchProxy::Direct);
    pending_state.pending = Some(Pending {
        before: before.clone(),
        after: after.clone(),
        previous: Some(previous),
    });

    let mut unchanged = pending_state.clone();
    assert_eq!(recover_pending(&mut unchanged, before).unwrap(), after);
    assert_eq!(unchanged.last_account.as_deref(), Some("b"));
    let mut applied = pending_state.clone();
    let applied_edited = after.map(|document| document.replace("KEEP=before", "KEEP=new"));
    assert_eq!(
        recover_pending(&mut applied, applied_edited.clone()).unwrap(),
        applied_edited
    );
    assert_eq!(applied.last_account.as_deref(), Some("b"));

    let edited = a
        .replace(":8000", ":8001")
        .replace("KEEP=before", "KEEP=new");
    let current = recover_pending(&mut pending_state, Some(edited)).unwrap();
    let (state, restored) = project(
        pending_state,
        current,
        "b",
        CodexLaunchProxy::ClientDefaults,
    );
    let restored = restored.unwrap();
    assert!(restored.contains("KEEP=new"));
    assert_eq!(
        parse_proxy_variables(&restored).unwrap()["https_proxy"],
        "http://b.invalid:9000"
    );
    assert_eq!(
        parse_proxy_variables(state.defaults["a"].as_deref().unwrap()).unwrap()["https_proxy"],
        "http://a.invalid:8001"
    );
}

#[test]
fn unrelated_backslashes_and_comments_are_preserved_when_configuring_proxy() {
    let original = "# NOTE='an unmatched quote in a comment\nWORKSPACE=C:\\work\\\n";
    let (state, projected) = project(
        State::default(),
        Some(original.into()),
        "a",
        CodexLaunchProxy::Managed(41001),
    );
    assert!(projected.as_deref().unwrap().starts_with(original));
    let (_, restored) = project(state, projected, "a", CodexLaunchProxy::ClientDefaults);
    assert_eq!(restored.as_deref(), Some(original));
    assert_eq!(
        parts("HTTPS_PROXY=bad\\\n").unwrap_err(),
        "PROXY_ENV_UNSUPPORTED"
    );
}

#[test]
fn a_new_account_can_start_after_128_accounts_have_saved_defaults() {
    let mut state = State::default();
    for index in 0..128 {
        // Existing releases saved the full document, not only assignments.
        state.defaults.insert(
            format!("account-{index}"),
            Some("HTTPS_PROXY=http://client.invalid:7890\nKEEP=legacy\n".into()),
        );
    }
    let (state, projected) = project(
        state,
        Some("KEEP=current\nHTTPS_PROXY=http://new.invalid:9000\n".into()),
        "new",
        CodexLaunchProxy::Managed(41001),
    );
    assert_eq!(state.defaults.len(), 129);
    assert_eq!(
        state.defaults["new"].as_deref(),
        Some("HTTPS_PROXY=http://new.invalid:9000\n")
    );
    let (_, restored) = project(
        state,
        projected,
        "account-127",
        CodexLaunchProxy::ClientDefaults,
    );
    let restored = restored.unwrap();
    assert!(restored.contains("KEEP=current\n"));
    assert!(!restored.contains("KEEP=legacy"));
    assert_eq!(
        parse_proxy_variables(&restored).unwrap()["https_proxy"],
        "http://client.invalid:7890"
    );
}

#[test]
fn clearing_an_account_binding_restores_only_its_managed_assignments() {
    let original = "HTTPS_PROXY=http://client.invalid:7890\nKEEP=before\n";
    let provider = super::super::codex_instance::provider_gateway_bind_account_id("a").unwrap();
    let (state, mut managed) = project(
        State::default(),
        Some(original.into()),
        &provider,
        CodexLaunchProxy::Managed(41001),
    );
    assert_eq!(managed_binding_owner(&state, "b"), None);
    assert_eq!(managed_binding_owner(&state, "a"), Some(provider.as_str()));
    let changed = managed.take().unwrap().replace("KEEP=before", "KEEP=after");
    let (state, restored) = project(state, Some(changed), &provider, CodexLaunchProxy::Inherit);
    assert_eq!(managed_binding_owner(&state, "a"), None);
    let restored = restored.unwrap();
    assert!(restored.contains("KEEP=after"));
    assert!(!restored.contains("41001"));
    assert_eq!(parse_proxy_variables(&restored).unwrap()["https_proxy"], "http://client.invalid:7890");
}

#[test]
fn cancelling_a_launch_removes_only_the_managed_route() {
    let original = "HTTPS_PROXY=http://client.invalid:7890\nKEEP=before\n";
    let (state, after) = project(
        State::default(),
        Some(original.into()),
        "a",
        CodexLaunchProxy::Managed(41001),
    );
    let applied = state.active.clone().unwrap();
    let edited = after.unwrap().replace("KEEP=before", "KEEP=edited");
    let (state, restored) = cancelled_projection(state, Some(&edited), &applied).unwrap();
    assert_eq!(restored.as_deref(), Some("KEEP=edited\nHTTPS_PROXY=http://client.invalid:7890\n"));
    assert!(state.active.is_none());
    assert!(state.pending.is_none());
    assert_eq!(state.last_account.as_deref(), Some("a"));
}

#[test]
fn cancellation_leaves_a_newer_proxy_projection_untouched() {
    let (state, first) = project(State::default(), None, "a", CodexLaunchProxy::Managed(41001));
    let cancelled = state.active.clone().unwrap();
    let (state, newer) = project(state, first, "a", CodexLaunchProxy::Managed(41002));
    let result = cancelled_projection(state, newer.as_deref(), &cancelled);
    assert!(matches!(result, Err(error) if error == CONFLICT));
}
