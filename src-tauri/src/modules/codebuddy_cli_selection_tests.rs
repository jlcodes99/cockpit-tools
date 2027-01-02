use super::{AccountRef, DefaultCliSelection, Region};
use std::sync::{Arc, Mutex, mpsc};

fn account(region: Region) -> AccountRef {
    AccountRef { region, account_id: "fixture-account".into() }
}

#[test]
fn codebuddy_cli_personal_terminal_request_preserves_the_id_and_an_independent_working_directory() {
    use super::{LaunchAccount, LaunchRequest, LaunchTarget};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let dir = root.join("test dir with spaces");
    let target: LaunchTarget = serde_json::from_value(serde_json::json!({
        "kind": "account", "account": {"cliLoginId": "same-id"},
        "workingDir": dir, "rememberWorkingDir":true
    })).unwrap();
    assert!(target.remembers_working_dir());
    let LaunchTarget::Account { account, working_dir, .. } = target else { panic!() };
    let request = LaunchRequest {
        account,
        data_dir: root.into(),
        working_dir: working_dir.unwrap(),
        instance_id: None,
        resume: None,
        recover: false,
        custom_command: None,
        language: "en".into(),
    };
    let decoded = LaunchRequest::decode(&request.encode().unwrap()).unwrap();
    let payload = serde_json::to_value(&decoded).unwrap();
    assert_eq!(payload["account"], serde_json::json!({"cliLoginId":"same-id"}));
    assert_eq!(decoded.cli_command().unwrap_err(), "workingDirInvalid");
    std::fs::create_dir(&dir).unwrap();
    decoded.remember_working_dir().unwrap();
    assert_eq!(super::read_working_dir(root, &decoded.account).unwrap(), Some(dir));
    let editor = LaunchAccount::Editor(AccountRef { account_id: "same-id".into(), region: Region::China });
    assert_eq!(super::read_working_dir(root, &editor).unwrap(), None);
    assert_eq!(super::read_working_dir(root, &LaunchAccount::Personal { id: "another".into() }).unwrap(), None);
}

#[test]
fn codebuddy_selection_blocks_old_refresh_even_when_pointer_publication_fails() {
    let gate = DefaultCliSelection::default();
    let result = gate.select(account(Region::China), || Err("fixture publication failure".into()), || panic!("auth must not change after publication failure"));
    assert!(result.is_err());
    gate.refresh(&account(Region::International), || true, || panic!("stale pointer must not authorize old refresh")).unwrap();
}

#[test]
fn codebuddy_selection_holds_lock_during_publication_and_auth_write() {
    let gate = DefaultCliSelection::default();
    gate.select(account(Region::China), || {
        assert!(gate.0.try_lock().is_err());
        Ok(())
    }, || {
        assert!(gate.0.try_lock().is_err());
        Ok(())
    }).unwrap();
    gate.refresh(&account(Region::China), || {
        assert!(gate.0.try_lock().is_err());
        true
    }, || {
        assert!(gate.0.try_lock().is_err());
        Ok(())
    }).unwrap();
}

#[test]
fn codebuddy_selection_refresh_before_switch_finishes_before_new_auth() {
    let gate = Arc::new(DefaultCliSelection::default());
    let events = Arc::new(Mutex::new(Vec::new()));
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let refresh = {
        let gate = gate.clone();
        let events = events.clone();
        std::thread::spawn(move || gate.refresh(&account(Region::International), || {
            entered_tx.send(()).unwrap();
            release_rx.recv().unwrap();
            true
        }, || { events.lock().unwrap().push("old-refresh"); Ok(()) }).unwrap())
    };
    entered_rx.recv().unwrap();
    assert!(gate.0.try_lock().is_err());
    let switch = {
        let gate = gate.clone();
        let events = events.clone();
        std::thread::spawn(move || gate.select(account(Region::China), || Ok(()), || {
            events.lock().unwrap().push("new-selection"); Ok(())
        }).unwrap())
    };
    release_tx.send(()).unwrap();
    refresh.join().unwrap();
    switch.join().unwrap();
    assert_eq!(*events.lock().unwrap(), ["old-refresh", "new-selection"]);
}

#[test]
fn codebuddy_selection_old_refresh_after_switch_is_skipped_and_selected_refresh_runs() {
    let gate = DefaultCliSelection::default();
    gate.select(account(Region::China), || Ok(()), || Ok(())).unwrap();
    gate.refresh(&account(Region::International), || true, || panic!("old account refresh")).unwrap();
    gate.refresh(&account(Region::China), || false, || panic!("pointer changed or deleted")).unwrap();
    let mut wrote = false;
    gate.refresh(&account(Region::China), || true, || { wrote = true; Ok(()) }).unwrap();
    assert!(wrote);
}

#[test]
fn codebuddy_selection_two_switches_cannot_interleave_publication_and_auth() {
    let gate = Arc::new(DefaultCliSelection::default());
    let events = Arc::new(Mutex::new(Vec::new()));
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let first = {
        let gate = gate.clone();
        let events = events.clone();
        std::thread::spawn(move || gate.select(account(Region::International), || {
            events.lock().unwrap().push("first-pointer");
            entered_tx.send(()).unwrap();
            release_rx.recv().unwrap();
            Ok(())
        }, || { events.lock().unwrap().push("first-auth"); Ok(()) }).unwrap())
    };
    entered_rx.recv().unwrap();
    assert!(gate.0.try_lock().is_err());
    let second = {
        let gate = gate.clone();
        let events = events.clone();
        std::thread::spawn(move || gate.select(account(Region::China), || {
            events.lock().unwrap().push("second-pointer"); Ok(())
        }, || { events.lock().unwrap().push("second-auth"); Ok(()) }).unwrap())
    };
    release_tx.send(()).unwrap();
    first.join().unwrap();
    second.join().unwrap();
    assert_eq!(*events.lock().unwrap(), ["first-pointer", "first-auth", "second-pointer", "second-auth"]);
    assert_eq!(*gate.0.lock().unwrap(), Some(account(Region::China)));
}
