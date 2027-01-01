//! Same WorkBuddy member, different login authority. Both processes here are
//! local protocol fixtures; no installed CLI, credentials or upstream calls.
use super::*;

fn gateway(root: &Path, cli: bool) -> Arc<Registry> {
    let sessions = if cli {
        "identity.workbuddy-cli-sessions"
    } else {
        "identity.workbuddy-sessions"
    };
    Arc::new(
        Registry::new(
            root.join("identity.antigravity-sessions"),
            root.join(sessions),
        )
        .with_antigravity_fixture(true),
    )
}

fn login(root: &Path) -> LaunchConfig {
    let mut config = shared("workbuddy", "fixture-account");
    let mut binding = workbuddy_cli::Binding::fixture(&config.account_id);
    let cli = Arc::get_mut(&mut binding).unwrap();
    cli.home = root.join("login");
    cli.node = fixture_node().unwrap();
    cli.entry = cli.home.join("peer.cjs");
    std::fs::create_dir_all(cli.home.join(".codebuddy")).unwrap();
    std::fs::write(cli.home.join("fixture-user"), &cli.subject).unwrap();
    std::fs::write(&cli.entry, include_str!("workbuddy_cli_fixture.cjs")).unwrap();
    config.access_token.clear();
    config.domestic = true;
    config.source_generation = cli.generation.clone();
    config.standalone_cli = Some(binding);
    config.effort = "low".into();
    config
}

fn prompt() -> Value {
    json!({"model":"workbuddy/fixture-model","input":"A-deadbeef",
        "tools":[{"type":"function","name":"inert_probe","description":"Test only",
            "parameters":{"type":"object","properties":{}}}]})
}

fn refused<T>(result: Result<T, ServiceError>) {
    let error = result
        .err()
        .expect("source switch must be rejected before dispatch");
    assert_eq!(error.status, 409);
    assert_eq!(error.code, "workbuddy_cli_source_changed");
    assert!(error.upstream_not_sent);
}

#[tokio::test]
async fn standalone_cli_to_desktop_rejects_same_member_without_retiring_live_session() {
    tokio::time::timeout(Duration::from_secs(30), async {
        let root = tempfile::tempdir().unwrap();
        let owner = Owner {
            caller_id: "caller".into(),
            thread_id: "live".into(),
        };
        let (_keep, stop) = watch::channel(false);
        let stop = StopSignal(stop);
        let reg = gateway(root.path(), true);
        let cli = login(root.path());
        let first = committed(&reg, &owner, cli.clone(), prompt(), &stop).await;
        let mut next = prompt();
        next["input"] = json!("continue");
        next["previous_response_id"] = first["id"].clone();
        let mut desktop = shared("workbuddy", "fixture-account");
        desktop.source_generation = "wb2:desktop".into();
        // A matching pair of desktop labels is not proof of the live login.
        // Use the real fixture actor without mutating its registry entry.
        let live = owner_entry(&reg.index.lock().unwrap(), &owner).unwrap();
        let actor = live.actor.get().unwrap().as_ref().unwrap();
        let selected = Source::from_config(&desktop);
        refused(selected.check_previous(&desktop.source_generation, Some(actor)));
        refused(
            reg.respond(
                owner.clone(),
                desktop.clone(),
                &next,
                stop.clone(),
                false,
                None,
            )
            .await,
        );
        // Even a stale label copied from the old selection must not authorize
        // a desktop grant to reuse a running CLI.
        desktop.source_generation = cli.source_generation.clone();
        refused(
            reg.respond(owner.clone(), desktop, &next, stop.clone(), false, None)
                .await,
        );
        let second = committed(&reg, &owner, cli, next, &stop).await;
        assert_eq!(second["output"][0]["content"][0]["text"], "A-deadbeef");
        assert_eq!(
            std::fs::read_to_string(root.path().join("login/prompts"))
                .unwrap()
                .lines()
                .count(),
            2
        );
        reg.shutdown().await;
    })
    .await
    .expect("offline source-switch test timed out");
}

#[tokio::test]
async fn standalone_login_switch_after_restart_rejects_ids_and_full_history_both_ways() {
    tokio::time::timeout(Duration::from_secs(35), async {
        for (from_cli, dedicated) in [(true, false), (false, false), (true, true)] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let mut cli = login(root);
            let mut desktop = shared("workbuddy", "fixture-account");
            if dedicated {
                for config in [&mut cli, &mut desktop] {
                    config.shared_pool = false;
                    config.account_id = "legacy-codex-alias".into();
                }
            }
            let (original, switched) = if from_cli {
                (cli, desktop)
            } else {
                (desktop, cli)
            };
            let thread = uuid::Uuid::new_v4().to_string();
            let local = LocalProfile::fixture(root.join("home"), root.to_owned(), &thread);
            let owner = Owner {
                caller_id: local.scope().into(),
                thread_id: thread,
            };
            let (_keep, stop) = watch::channel(false);
            let stop = StopSignal(stop);
            let first = gateway(root, from_cli);
            let doc = committed(&first, &owner, original, prompt(), &stop).await;
            first.shutdown().await;
            drop(first);

            let next = gateway(root, !from_cli);
            let by_id = json!({"previous_response_id":doc["id"], "input":"continue"});
            refused(
                next.pool_continuation(&owner.caller_id, &by_id, None, false, None)
                    .await,
            );
            let history = json!({"model":"workbuddy/fixture-model", "input":[
                {"role":"user","content":"A-deadbeef"},{"role":"assistant","content":"prior reply"},
                {"role":"user","content":"continue"}]});
            refused(
                next.pool_continuation(
                    &owner.caller_id,
                    &history,
                    Some(&owner.thread_id),
                    false,
                    None,
                )
                .await,
            );
            if from_cli && !dedicated {
                // Codex-managed profiles resolve their own sessions root, not
                // the listener's root. A local transcript must not bypass it.
                let local_gateway = registry(&root.join("listener"));
                refused(
                    local_gateway
                        .pool_continuation(
                            &owner.caller_id,
                            &history,
                            Some(&owner.thread_id),
                            false,
                            Some(&local),
                        )
                        .await,
                );
                local_gateway.shutdown().await;
            }
            refused(
                next.respond(
                    owner.clone(),
                    switched.clone(),
                    &history,
                    stop.clone(),
                    false,
                    None,
                )
                .await,
            );
            assert!(!next.has_owner(&owner));
            let fresh = Owner {
                thread_id: "fresh".into(),
                ..owner.clone()
            };
            committed(&next, &fresh, switched, prompt(), &stop).await;
            next.shutdown().await;

            // The rejected switch did not move, overwrite or clear the original checkpoint.
            let restored = gateway(root, from_cli);
            let saved = restored
                .pool_continuation(&owner.caller_id, &by_id, None, false, None)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(saved.thread_id, owner.thread_id);
            assert_eq!(
                saved
                    .source_generation
                    .starts_with(workbuddy_cli::GENERATION_PREFIX),
                from_cli
            );
            restored.shutdown().await;
        }
    })
    .await
    .expect("offline restart test timed out");
}
