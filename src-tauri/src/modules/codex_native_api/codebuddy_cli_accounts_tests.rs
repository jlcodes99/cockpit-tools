use super::super::{read_installation, VERIFIED_VERSION};
use super::*;

fn login(uid: &str) -> PersonalLogin {
    PersonalLogin {
        subject: uid.to_owned(),
        name: "test member".to_owned(),
        plan_type: None,
        signed_in_at: 1234,
    }
}

fn fixture(
    root: &Path,
    uid: &str,
    marker: &str,
    reauthorize: bool,
) -> (Pending, authorize::Runtime) {
    let package = root.join("test-package");
    fs::create_dir_all(package.join("bin")).unwrap();
    fs::write(package.join("bin/codebuddy"), "").unwrap();
    fs::write(
        package.join("package.json"),
        serde_json::json!({
            "name":"@tencent-ai/codebuddy-code","version":VERIFIED_VERSION,
        })
        .to_string(),
    )
    .unwrap();
    let index = root.join(INDEX);
    let previous = index
        .is_file()
        .then(|| Arc::new(read_installation(&index).ok().unwrap()));
    let expected = reauthorize.then(|| {
        (
            previous.as_ref().unwrap().config.profiles[0]
                .member_id
                .clone(),
            "alice".into(),
        )
    });
    let staging = tempfile::tempdir_in(root).unwrap();
    fs::create_dir(staging.path().join(".codebuddy")).unwrap();
    let file = auth_path(staging.path());
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(
        file,
        serde_json::json!({"account":{"uid":uid},"auth":{"accessToken":marker}}).to_string(),
    )
    .unwrap();
    (
        Pending {
            root: root.to_owned(),
            staging,
            expected,
            previous,
            index: read_index(&index).unwrap(),
        },
        authorize::Runtime {
            node: std::env::current_exe().unwrap(),
            package,
        },
    )
}

#[test]
fn codebuddy_cli_labels_recycle_restore_and_relogin_keep_ownership_and_history() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let (p, runtime) = fixture(root, "alice", "original", false);
    let (id, a) = write_login(p, runtime, login("alice")).unwrap();
    let member = format!("{PREFIX}{id}");
    let first = a.profile(&member).unwrap();
    let home = first.profile_home.clone();
    let label = || Change::Label {
        id: id.clone(), tags: vec![" Home ".into(), "home".into(), "".into()], notes: " A ".into(),
    };
    let saved = change_index(root, &a, label()).unwrap();
    let edited = saved.profile(&member).unwrap();
    assert_eq!(edited.details.tags, ["Home"]);
    assert_eq!(edited.details.notes, "A");
    assert!(Arc::ptr_eq(&first.credits, &edited.credits));
    assert_eq!(change_index(root, &a, label()).err().as_deref(), Some("CODEBUDDY_CLI_CHANGED"));
    let invalid = Change::Recycle(vec![id.clone(), "another".into()]);
    assert!(change_index(root, &saved, invalid).is_err());
    let recycle = || Change::Recycle(vec![id.clone()]);
    let bin = change_index(root, &saved, recycle()).unwrap();
    assert!(bin.profile(&member).is_none());
    assert!(terminal_command(root, &id).is_err());
    assert!(auth_path(&home).exists());
    let key = bin.config.profiles[0].details.recycled.as_ref().unwrap().id;
    let restored = change_index(root, &bin, Change::Restore(key)).unwrap();
    assert_eq!(personal_home(&restored, &id).unwrap(), home);
    assert_eq!(restored.profile(&member).unwrap().details.notes, "A");
    assert!(terminal_command(root, &id).is_ok());
    let bin = change_index(root, &restored, recycle()).unwrap();
    assert!(change_index(root, &bin, Change::Restore(key)).is_err());
    let (p, runtime) = fixture(root, "alice", "renewed", false);
    let (after, renewed) = write_login(p, runtime, login("alice")).unwrap();
    assert_eq!(id, after);
    assert_eq!(renewed.config.profiles.len(), 1);
    assert_eq!(renewed.profile(&member).unwrap().details.tags, ["Home"]);
    assert_eq!(personal_home(&renewed, &id).unwrap(), home);
}

#[test]
fn codebuddy_cli_terminal_uses_only_the_selected_verified_personal_home() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (p, r) = fixture(root, "alice", "private-a", false);
    let (other_id, first) = write_login(p, r, login("alice")).unwrap();
    let (p, r) = fixture(root, "bob", "private-b", false);
    let (id, cli) = write_login(p, r, login("bob")).unwrap();
    let home = &cli.config.profiles[1].profile_home;
    let command = terminal_command(root, &id).unwrap();
    let vars: std::collections::HashMap<_, _> = command.get_envs()
        .filter_map(|(k, v)| v.map(|value| (k.to_string_lossy().to_string(), value)))
        .collect();
    assert_eq!(vars["HOME"], home.as_os_str());
    assert_eq!(vars["USERPROFILE"], home.as_os_str());
    assert_eq!(vars["CODEBUDDY_CONFIG_DIR"], home.join(".codebuddy").as_os_str());
    assert_eq!(vars["CODEBUDDY_INTERNET_ENVIRONMENT"], "internal");
    assert!(!vars.contains_key("CODEBUDDY_AUTH_TOKEN"));
    assert!(!vars.contains_key("CODEBUDDY_API_KEY"));
    assert_eq!(command.get_program(), cli.config.node_path);
    assert_eq!(command.get_args().collect::<Vec<_>>(), [cli.config.package_dir.join("bin/codebuddy")]);
    assert_ne!(home, &first.config.profiles[0].profile_home);
    assert_eq!(terminal_command(root, "unknown").unwrap_err(), "accountMissing");
    let path = auth_path(home);
    fs::write(&path, r#"{"account":{"uid":"alice"}}"#).unwrap();
    assert_eq!(terminal_command(root, &id).unwrap_err(), "cliLoginRequired");
    fs::remove_file(path).unwrap();
    assert_eq!(terminal_command(root, &id).unwrap_err(), "cliLoginRequired");
    assert!(terminal_command(root, &other_id).is_ok());
}

#[test]
fn codebuddy_cli_adds_without_desktop_and_reauthenticates_only_the_same_personal_account() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (p, r) = fixture(root, "Alice", "first-token", false);
    let (id, cli) = write_login(p, r, login("alice")).unwrap();
    let profile = &cli.config.profiles[0];
    let home = profile.profile_home.clone();
    let binding = cli.bind(profile).ok().unwrap();
    assert!(id.starts_with("codebuddy_cli_"));
    assert_eq!(binding.subject, "alice");
    assert_eq!(view(profile).unwrap().name, "test member");
    assert!(
        cli.profile(&profile.member_id).is_some()
            && cli.profile("workbuddy-oauth:unrelated").is_none()
    );
    fs::write(home.join(".codebuddy/keep"), "history").unwrap();
    let unchanged = fs::read(root.join(INDEX)).unwrap();
    let before = fs::read(auth_path(&home)).unwrap();
    for (reported, stored) in [("bob", "bob"), ("alice", "someone-else")] {
        let (p, r) = fixture(root, stored, "incorrect-token", true);
        let staging = p.staging.path().to_owned();
        assert!(matches!(write_login(p,r,login(reported)),Err(e) if e==MISMATCH));
        assert!(!staging.exists());
        assert_eq!(fs::read(auth_path(&home)).unwrap(), before);
        assert_eq!(fs::read(root.join(INDEX)).unwrap(), unchanged);
    }
    let (p, r) = fixture(root, "alice", "second-token", true);
    let (again, updated) = write_login(p, r, login("alice")).unwrap();
    assert_eq!(again, id);
    assert_eq!(updated.config.profiles.len(), 1);
    assert_eq!(updated.config.profiles[0].profile_home, home);
    assert!(fs::read_to_string(auth_path(&home))
        .unwrap()
        .contains("second-token"));
    assert_eq!(
        fs::read_to_string(home.join(".codebuddy/keep")).unwrap(),
        "history"
    );
    let (p, r) = fixture(root, "bob", "third-token", false);
    let (other, updated) = write_login(p, r, login("bob")).unwrap();
    assert_ne!(other, id);
    assert_eq!(updated.config.profiles.len(), 2);
    assert_ne!(updated.config.profiles[1].profile_home, home);
    for doc in [
        fs::read_to_string(root.join(INDEX)).unwrap(),
        serde_json::to_string(&view(&updated.config.profiles[1])).unwrap(),
    ] {
        assert!(
            !doc.contains("token") && !doc.contains("accessToken") && !doc.contains("refreshToken")
        );
    }
}

#[test]
fn codebuddy_cli_missing_profile_can_be_reauthorized_without_the_desktop() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (p, r) = fixture(root, "alice", "first", false);
    let (id, cli) = write_login(p, r, login("alice")).unwrap();
    let home = &cli.config.profiles[0].profile_home;
    fs::remove_dir_all(home).unwrap();
    let (p, r) = fixture(root, "alice", "replacement", true);
    let old = &p.previous.as_ref().unwrap().config.profiles[0];
    assert!(view(old).unwrap().needs_login);
    let (again, cli) = write_login(p, r, login("alice")).unwrap();
    assert_eq!(id, again);
    assert!(!view(&cli.config.profiles[0]).unwrap().needs_login);
    assert_ne!(cli.config.profiles[0].profile_home, *home);
}

#[test]
fn codebuddy_cli_does_not_publish_a_stale_login_over_another_newer_profile() {
    let dir = tempfile::tempdir().unwrap();
    let (pending, r) = fixture(dir.path(), "alice", "new", false);
    let staging = pending.staging.path().to_owned();
    fs::write(dir.path().join(INDEX), "concurrent").unwrap();
    assert!(matches!(write_login(pending,r,login("alice")),Err(e) if e=="CODEBUDDY_CLI_CHANGED"));
    assert!(!staging.exists());
    assert_eq!(
        fs::read_to_string(dir.path().join(INDEX)).unwrap(),
        "concurrent"
    );
}

#[test]
fn codebuddy_cli_cancel_is_scoped_to_the_active_attempt() {
    let (guard, rx) = claim("active".into()).unwrap();
    assert!(claim("other".into()).is_err());
    cancel("other");
    assert!(!*rx.borrow());
    cancel("active");
    assert!(*rx.borrow());
    drop(guard);
    assert!(claim("next".into()).is_ok());
}

#[test]
fn codebuddy_cli_refuses_an_organization_or_missing_id() {
    for raw in [
        r#"{"account":{"uid":"alice","enterpriseId":"org"}}"#,
        r#"{"account":{"uid":null}}"#,
        r#"{"account":{"uid":"alice","enterpriseId":1}}"#,
    ] {
        assert!(authorize::verify_stored_user(raw, "alice").is_err());
    }
    assert!(authorize::verify_stored_user(r#"{"account":{"uid":42}}"#, "42").is_ok());
}

// The production registry is process-wide. Keep every account, login and
// bound profile in a disposable process, including when tests run in parallel.
#[tokio::test]
async fn codebuddy_cli_signin_to_t3_and_codex_without_any_desktop_login() {
    use crate::modules::{
        codex_account,
        codex_local_access::{self, AcpLaunchPlatform},
        t3code_provider_bindings::extensions,
    };
    const CHILD: &str = "COCKPIT_CLI_LOGIN_FIXTURE";
    if std::env::var_os(CHILD).is_none() {
        let isolated = tempfile::tempdir().unwrap();
        let root = isolated.path().canonicalize().unwrap();
        let test = concat!(
            module_path!(),
            "::codebuddy_cli_signin_to_t3_and_codex_without_any_desktop_login"
        )
        .split_once("::")
        .unwrap()
        .1;
        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let output = cmd
            .args(["--exact", test])
            .env(CHILD, &root)
            .env("COCKPIT_TOOLS_TEST_DATA_DIR", &root)
            .env("COCKPIT_TOOLS_DATA_DIR", &root)
            .env("CODEX_HOME", root.join("codex"))
            .env("HOME", &root)
            .env("USERPROFILE", &root)
            .env_remove("COCKPIT_WB_CLI_LIVE")
            .env_remove("COCKPIT_WB_CLI_TEST_CONFIG")
            .current_dir(&root)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && text.contains("1 passed"),
            "{text} {}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let root = PathBuf::from(std::env::var_os(CHILD).unwrap());
    let (p, mut runtime) = fixture(&root, "alice", "test-only", false);
    runtime.node = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join(if cfg!(windows) { "node.exe" } else { "node" }))
        .find(|p| p.is_file())
        .unwrap();
    let (_, seed) = write_login(p, runtime, login("alice")).unwrap();
    let entry = seed.config.package_dir.join("bin/codebuddy");
    let auth_suffix = auth_path(Path::new(""));
    // No network access, browser launch, real provider or credential.
    fs::write(&entry,format!(r#"
const fs=require('node:fs'),p=require('node:path'),assert=require('node:assert/strict');
assert(!process.env.CODEBUDDY_AUTH_TOKEN&&!process.env.CODEBUDDY_API_KEY);
assert.equal(process.env.CODEBUDDY_INTERNET_ENVIRONMENT,'internal');
const auth=p.join(process.env.HOME,{});
let signed=false;
require('node:readline').createInterface({{input:process.stdin}}).on('line',l=>{{
  const {{method,id,params}}=JSON.parse(l);
  const send=r=>console.log(JSON.stringify({{jsonrpc:'2.0',id,result:r}}));
  if (method==='initialize')return send({{protocolVersion:1,authMethods:[{{id:'internal'}}]}});
  if (method==='authenticate'){{
    assert(!fs.existsSync(auth));assert.equal(params.methodId,'internal');
    fs.mkdirSync(p.dirname(auth),{{recursive:true}});
    fs.writeFileSync(auth,JSON.stringify({{account:{{uid:'bob'}},auth:{{accessToken:'fixture-only'}}}}));
    console.log(JSON.stringify({{jsonrpc:'2.0',method:'_codebuddy.ai/authUrl',params:{{}}}}));
    signed=true;return send({{}});
  }}
  assert.equal(method,'_codebuddy.ai/getUserInfo');
  return send(signed?{{userInfo:{{userId:'bob',userNickname:'Bob'}}}}:{{}});
}});"#,serde_json::to_string(&auth_suffix).unwrap())).unwrap();
    *registry().write().unwrap() = Some(Ok(Arc::new(seed)));
    let p = prepare(None).unwrap();
    let (runtime, actual) = authorize::run(&p).await.unwrap();
    let (id, cli) = write_login(p, runtime, actual).unwrap();
    assert_eq!(cli.config.profiles.len(), 2);
    let home = cli.config.profiles[1].profile_home.clone();
    *registry().write().unwrap() = Some(Ok(Arc::new(cli)));
    assert_eq!(get(&id).unwrap().name, "Bob");
    assert!(!get(&id).unwrap().needs_login);
    assert!(super::super::credits::automatic_member(&format!("{PREFIX}{id}")));
    {
        use crate::modules::codebuddy_cli::{self as cli, LaunchAccount, LaunchTarget, InstanceDraft};
        let create = |name: &str, dir: PathBuf| InstanceDraft {
            id: None, name: name.into(), working_dir: dir, account: LaunchAccount::Personal { id: id.clone() },
        };
        let a = root.join("project a");
        let b = root.join("project b");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        let first = cli::save_instance(create("A", a.clone())).unwrap()[0].id;
        let second = cli::save_instance(create("B", b.clone())).unwrap()[1].id;
        let target = |id, name: &str| LaunchTarget::Instance {
            id, working_dir: None, cli_login_id: Some(name.into()),
        };
        assert!(cli::prepare_launch(target(first, "not-bob"), None).is_err());
        for (key, cwd) in [(first, &a), (second, &b)] {
            let request = cli::prepare_launch(target(key, &id), None).unwrap();
            let value = serde_json::to_value(&request).unwrap();
            assert_eq!(value["working_dir"], serde_json::json!(cwd));
            assert!(!value.to_string().contains("fixture-only"));
        }
        let bin = Change::Recycle(vec![id.clone()]);
        change(bin).await.unwrap();
        assert!(!super::super::credits::automatic_member(&format!("{PREFIX}{id}")));
        assert!(cli::prepare_launch(target(first, &id), None).is_err());
        assert!(super::super::t3_profile(&id).unwrap().is_none());
        let entries = recycled().unwrap();
        assert_eq!(entries.len(), 1);
        change(Change::Restore(entries[0].id)).await.unwrap();
        assert!(cli::prepare_launch(target(first, &id), None).is_ok());
        let mut draft = create("changed", b.clone());
        draft.id = Some(first);
        let updated = cli::save_instance(draft).unwrap();
        assert_eq!(updated[0].working_dir, b);
        assert_eq!(cli::remove_instance(first).unwrap().len(), 1);
        assert!(cli::prepare_launch(target(first, &id), None).is_err());
        assert!(cli::prepare_launch(target(second, &id), None).is_ok());
        assert!(a.exists() && b.exists() && auth_path(&home).exists());
    }
    let dir = root.join("t3");
    let binding =
        extensions::write_extended_account_binding(&dir, "personal", "workbuddy", &id).unwrap();
    let file = PathBuf::from(binding.config_patch["commandArgs"][0].as_str().unwrap());
    let t3_data = fs::read_to_string(file.parent().unwrap().join("auth-secret.json")).unwrap();
    assert!(!t3_data.contains("accessToken") && !t3_data.contains("fixture-only"));
    let spec: serde_json::Value = serde_json::from_str(&t3_data).unwrap();
    assert_eq!(spec["source"], "official-cli");
    assert_eq!(spec["accountId"], id);
    assert_eq!(spec["home"], serde_json::json!(home));
    fs::write(&entry, include_str!("workbuddy_cli_fixture.cjs")).unwrap();
    fs::write(home.join("fixture-user"), "bob").unwrap();
    let platform = AcpLaunchPlatform::Workbuddy;
    let models = codex_local_access::refresh_acp_models(platform, id.clone())
        .await
        .unwrap();
    assert!(models.iter().any(|m| m.id == "deepseek-v4.1-flash"));
    let saved = codex_account::upsert_acp_account(platform, &id, models, None).unwrap();
    let restored = codex_account::load_account(&saved.id).unwrap();
    assert_eq!(restored.api_credential_ref.as_deref(), Some(id.as_str()));
    assert!(!restored.acp_models.is_empty() && restored.openai_api_key.is_none());
    assert!(!root
        .join("workbuddy_accounts")
        .join(format!("{id}.json"))
        .exists());
}
