use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

struct Profile {
    home: tempfile::TempDir,
    data: PathBuf,
    profile: PathBuf,
}

impl Profile {
    fn new(rows: &[Value]) -> Self {
        let home = tempfile::tempdir().unwrap();
        let data = home.path().join("store");
        let profile = home.path().join("profile");
        fs::create_dir_all(data.join("codex_accounts")).unwrap();
        fs::create_dir(&profile).unwrap();
        let summaries: Vec<_> = rows
            .iter()
            .map(|row| {
                fs::write(
                    data.join("codex_accounts")
                        .join(format!("{}.json", row["id"].as_str().unwrap())),
                    serde_json::to_vec(row).unwrap(),
                )
                .unwrap();
                json!({"id":row["id"],"email":row["email"],"created_at":1,"last_used":1})
            })
            .collect();
        fs::write(
            data.join("codex_accounts.json"),
            json!({
                "version":"1.0","detail_schema_version":2,"accounts":summaries
            })
            .to_string(),
        )
        .unwrap();
        Self {
            home,
            data,
            profile,
        }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cockpit-cli"));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        command
            .current_dir(&self.home)
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path())
            .env("XDG_DATA_HOME", self.home.path().join(".local/share"))
            .env("COCKPIT_TOOLS_DATA_DIR", &self.data)
            .env("CODEX_HOME", &self.profile)
            .env_remove("COCKPIT_TOOLS_PROFILE")
            .arg("--json");
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command().args(args).output().unwrap()
    }
}

fn account(id: &str) -> Value {
    json!({
        "id":id,"email":"fixture@example.invalid","auth_mode":"apikey","api_provider_mode":"custom",
        "api_provider_id":"fixture","api_provider_name":"Fixture","api_base_url":"https://example.invalid/v1",
        "openai_api_key":"fixture-key","tokens":{"access_token":"","id_token":""},"created_at":1,"last_used":1
    })
}

// dirs uses Windows Known Folders rather than HOME. The default-root
// migration test must never read an actual Windows user profile.
#[cfg(unix)]
#[test]
fn listing_does_not_move_old_production_files_into_custom_or_dev_profiles() {
    let p = Profile::new(&[account("local")]);
    let legacy = p
        .home
        .path()
        .join(if cfg!(target_os = "macos") {
            "Library/Application Support"
        } else {
            ".local/share"
        })
        .join("com.antigravity.cockpit-tools");
    let path = legacy.join("codex_accounts/old.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, account("old").to_string()).unwrap();
    fs::write(
        legacy.join("codex_accounts.json"),
        json!({"version":"1.0","accounts":[
            {"id":"old","email":"fixture@example.invalid","created_at":1,"last_used":1}
        ]})
        .to_string(),
    )
    .unwrap();
    let listed = p.run(&["list", "codex"]);
    assert!(listed.status.success());
    assert!(path.exists());
    assert!(!p.data.join("codex_accounts/old.json").exists());
    fs::create_dir_all(p.home.path().join(".cockpit_tools_dev/codex_accounts")).unwrap();
    let dev = p
        .command()
        .env_remove("COCKPIT_TOOLS_DATA_DIR")
        .env("COCKPIT_TOOLS_PROFILE", "dev")
        .args(["list", "codex"])
        .output()
        .unwrap();
    assert!(dev.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&dev.stdout).unwrap(),
        json!([])
    );
    assert!(path.exists());
    let production = p
        .command()
        .env_remove("COCKPIT_TOOLS_DATA_DIR")
        .args(["list", "codex"])
        .output()
        .unwrap();
    assert!(production.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&production.stdout).unwrap()[0]["id"],
        "old"
    );
    assert!(path.exists());
}

#[test]
fn plan_projection_is_not_a_switch_target_and_does_not_shadow_an_ordinary_email() {
    let mut plan = account("chatgpt_plan_00000000-0000-4000-a000-000000000001");
    plan["api_provider_id"] = json!("cockpit_chatgpt_plan");
    plan["openai_api_key"] = json!("chatgpt-plan-managed");
    let p = Profile::new(&[plan.clone(), account("ordinary")]);
    let listed = p.run(&["list", "codex"]);
    let rows: Vec<Value> = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(!p
        .run(&["switch", "codex", plan["id"].as_str().unwrap()])
        .status
        .success());
    assert!(!p.profile.join("auth.json").exists());
    assert!(p
        .run(&["switch", "codex", "fixture@example.invalid"])
        .status
        .success());
    let auth: Value =
        serde_json::from_slice(&fs::read(p.profile.join("auth.json")).unwrap()).unwrap();
    assert_eq!(auth["OPENAI_API_KEY"], "fixture-key");
}

#[test]
fn missing_detail_does_not_make_ambiguous_email_unique_or_block_an_explicit_id() {
    let p = Profile::new(&[account("first"), account("second")]);
    fs::remove_file(p.data.join("codex_accounts/second.json")).unwrap();
    let ambiguous = p.run(&["switch", "codex", "fixture@example.invalid"]);
    assert!(!ambiguous.status.success());
    assert!(!p.profile.join("auth.json").exists());
    let valid = p.run(&["switch", "codex", "first"]);
    assert!(
        valid.status.success(),
        "{}",
        String::from_utf8_lossy(&valid.stderr)
    );
    fs::remove_file(p.data.join("codex_accounts/first.json")).unwrap();
    assert!(!p.run(&["list", "codex"]).status.success());
}

#[test]
fn a_confirmed_deletion_does_not_block_the_remaining_email_or_report_lost_details() {
    let p = Profile::new(&[account("first"), account("deleted")]);
    fs::create_dir(p.data.join("codex_account_tombstones")).unwrap();
    fs::write(
        p.data.join("codex_account_tombstones/deleted.json"),
        r#"{"deleted":true}"#,
    )
    .unwrap();
    fs::remove_file(p.data.join("codex_accounts/deleted.json")).unwrap();
    let listed = p.run(&["list", "codex"]);
    assert!(listed.status.success());
    assert!(!String::from_utf8_lossy(&listed.stderr).contains("DETAILS_UNAVAILABLE"));
    assert_eq!(
        serde_json::from_slice::<Value>(&listed.stdout)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let switch = p.run(&["switch", "codex", "fixture@example.invalid"]);
    assert!(
        switch.status.success(),
        "{}",
        String::from_utf8_lossy(&switch.stderr)
    );
    assert!(!p.data.join("codex_accounts/deleted.json").exists());
}

#[test]
fn listing_a_store_without_an_index_is_read_only_and_switching_commits_it() {
    let p = Profile::new(&[account("one")]);
    fs::remove_file(p.data.join("codex_accounts.json")).unwrap();
    let index = p.data.join("codex_accounts.sqlite");
    let listed = p.run(&["list", "codex"]);
    assert!(listed.status.success());
    assert!(!index.exists());
    let switched = p.run(&["switch", "codex", "one"]);
    assert!(
        switched.status.success(),
        "{}",
        String::from_utf8_lossy(&switched.stderr)
    );
    assert!(index.exists());
}

#[test]
fn oauth_and_personal_tokens_use_the_desktop_shape_without_borrowing_previous_credentials() {
    for personal in [false, true] {
        let p = Profile::new(&[json!({
            "id":"fixture","email":"fixture@example.invalid","auth_mode":"oauth",
            "created_at":1,"last_used":2,"account_id":"workspace-a", "token_updated_at":1700000000,
            "tokens":{"access_token":"at-example-only", "id_token":if personal {""} else {"metadata"}}
        })]);
        let config = p.profile.join("config.toml");
        fs::write(&config, "forced_login_method='api'\nmodel_provider='chosen'\n[model_providers.chosen]\nname='Chosen'\n").unwrap();
        let path = p.profile.join("auth.json");
        fs::write(
            &path,
            r#"{"auth_mode":"apikey","OPENAI_API_KEY":"previous","other":42}"#,
        )
        .unwrap();
        let result = p.run(&["switch", "codex", "fixture"]);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let auth: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(auth["other"], 42);
        assert!(auth["OPENAI_API_KEY"].is_null());
        assert!(auth.get("type").is_none());
        if personal {
            assert_eq!(auth["personal_access_token"], "at-example-only");
            assert!(auth.get("auth_mode").is_none());
            assert!(auth.get("tokens").is_none());
        } else {
            assert_eq!(auth["auth_mode"], "chatgpt");
            assert_eq!(auth["last_refresh"], "2023-11-14T22:13:20Z");
            assert_eq!(auth["tokens"]["account_id"], "workspace-a");
            assert_eq!(auth["tokens"]["refresh_token"], "");
            assert!(auth.get("personal_access_token").is_none());
        }
        let text = fs::read_to_string(config).unwrap().replace(' ', "");
        assert!(text.contains("forced_login_method=\"chatgpt\""), "{text}");
        assert!(text.contains("model_provider='chosen'"), "{text}");
    }
}

#[test]
fn invalid_profile_does_not_partially_replace_the_previous_login() {
    let p = Profile::new(&[account("ok")]);
    let auth = p.profile.join("auth.json");
    let config = p.profile.join("config.toml");
    let marker = p.profile.join(".cockpit_codex_auth.json");
    fs::write(&auth, r#"{"OPENAI_API_KEY":"previous"}"#).unwrap();
    fs::write(&config, "broken = [").unwrap();
    fs::write(&marker, "old marker").unwrap();
    assert!(!p.run(&["switch", "codex", "ok"]).status.success());
    assert_eq!(
        fs::read_to_string(&auth).unwrap(),
        r#"{"OPENAI_API_KEY":"previous"}"#
    );
    assert_eq!(fs::read_to_string(&config).unwrap(), "broken = [");
    assert_eq!(fs::read_to_string(&marker).unwrap(), "old marker");
}

#[test]
fn desktop_only_projection_is_never_replaced_by_a_direct_key() {
    for (protocol, store) in [
        ("chat_completions", "file"),
        ("chat", "file"),
        ("responses", "ephemeral"),
    ] {
        let mut a = account("special");
        a["api_wire_api"] = json!(protocol);
        let p = Profile::new(&[a]);
        let original = format!("cli_auth_credentials_store = '{store}'");
        fs::write(p.profile.join("config.toml"), &original).unwrap();
        let res = p.run(&["switch", "codex", "special"]);
        assert!(!res.status.success(), "{protocol} / {store}");
        assert!(!p.profile.join("auth.json").exists());
        assert_eq!(
            fs::read_to_string(p.profile.join("config.toml")).unwrap(),
            original
        );
    }
}

#[test]
fn standalone_switch_aligns_an_existing_login_method_and_preserves_prompt_text() {
    let p = Profile::new(&[account("ok")]);
    let config = p.profile.join("config.toml");
    fs::write(
        &config,
        "forced_login_method = 'chatgpt'\ndeveloper_instructions = '''one\n\n\ntwo'''\n",
    )
    .unwrap();
    let res = p.run(&["switch", "codex", "ok"]);
    assert!(
        res.status.success(),
        "{}",
        String::from_utf8_lossy(&res.stderr)
    );
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("forced_login_method = \"api\""));
    assert!(text.contains("one\n\n\ntwo"));
}

#[test]
fn existing_plain_login_can_be_repaired_and_unrelated_desktop_fields_do_not_block_direct_mode() {
    let mut a = account("repair");
    a["api_wire_api"] = json!("responses");
    a["api_instance_access_mode"] = json!("direct");
    a["api_credential_ref"] = json!("annotation-from-desktop");
    a["api_image_generation_account_ids"] = json!(["unrelated"]);
    let p = Profile::new(&[a]);
    fs::write(p.profile.join("auth.json"), "{incomplete").unwrap();
    let result = p.run(&["switch", "codex", "repair"]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let auth: Value =
        serde_json::from_slice(&fs::read(p.profile.join("auth.json")).unwrap()).unwrap();
    assert_eq!(auth["OPENAI_API_KEY"], "fixture-key");
}

#[cfg(unix)]
#[test]
fn detail_only_production_upgrade_keeps_old_files_and_prefers_matching_new_details() {
    let p = Profile::new(&[]);
    let legacy = p
        .home
        .path()
        .join(if cfg!(target_os = "macos") {
            "Library/Application Support"
        } else {
            ".local/share"
        })
        .join("com.antigravity.cockpit-tools/codex_accounts");
    let current = p.home.path().join(".cockpit_tools/codex_accounts");
    fs::create_dir_all(&legacy).unwrap();
    fs::create_dir_all(&current).unwrap();
    let mut old = account("duplicate");
    old["email"] = json!("earlier@example.invalid");
    fs::write(legacy.join("duplicate.json"), old.to_string()).unwrap();
    fs::write(legacy.join("old.json"), account("old").to_string()).unwrap();
    fs::write(
        current.join("duplicate.json"),
        account("duplicate").to_string(),
    )
    .unwrap();
    let run = |args: &[&str]| {
        p.command()
            .env_remove("COCKPIT_TOOLS_DATA_DIR")
            .args(args)
            .output()
            .unwrap()
    };
    let list = run(&["list", "codex"]);
    assert!(
        list.status.success(),
        "{}",
        String::from_utf8_lossy(&list.stderr)
    );
    let rows: Vec<Value> = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows
        .iter()
        .all(|row| row["email"] == "fixture@example.invalid"));
    assert!(legacy.join("old.json").exists());
    let switch = run(&["switch", "codex", "old"]);
    assert!(
        switch.status.success(),
        "{}",
        String::from_utf8_lossy(&switch.stderr)
    );
    assert!(current.join("old.json").is_file());
    assert!(legacy.join("old.json").is_file());
}

#[tokio::test]
async fn gateway_switch_uses_only_the_matching_desktop_without_launching_or_retargeting() {
    use cockpit_core::modules::{
        automation_protocol::{CLIENT_ACTIONS_FEATURE, REQUEST_TYPE, RESPONSE_TYPE, VERSION},
        codex_account,
    };
    use futures_util::{SinkExt, StreamExt};
    use tokio::{
        net::TcpListener,
        time::{timeout, Duration},
    };
    use tokio_tungstenite::{accept_async, tungstenite::Message};

    for matches in [true, false] {
        let mut row = account("gateway");
        row["api_wire_api"] = json!("chat_completions");
        let p = Profile::new(&[row]);
        let file = p.data.join("server.json");
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        fs::write(&file,json!({
            "ws_port":listener.local_addr().unwrap().port(),"auth_token":"fixture","automation_version":VERSION,
            "automation_features":[CLIENT_ACTIONS_FEATURE]
        }).to_string()).unwrap();
        let mut cmd = tokio::process::Command::from(p.command());
        let cli = cmd
            .args(["switch", "codex", "gateway"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        let result = cli.spawn().unwrap();
        for step in 0..if matches { 2 } else { 1 } {
            let (stream, _) = timeout(Duration::from_secs(15), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let input: Value =
                serde_json::from_str(&ws.next().await.unwrap().unwrap().into_text().unwrap())
                    .unwrap();
            assert_eq!(input["type"], REQUEST_TYPE);
            let request = &input["payload"];
            let data = if step == 0 {
                assert_eq!(request["command"]["operation"], "codex_default_status");
                // A new desktop process appearing between the checks must not
                // receive the request intended for this one.
                fs::remove_file(&file).unwrap();
                json!({"profileKey":if matches {codex_account::profile_key(&p.profile)} else {"elsewhere".into()}})
            } else {
                assert_eq!(
                    request["command"],
                    json!({"operation":"switch","platform":"codex","accountId":"gateway"})
                );
                json!({"accountId":"gateway","effect":"client_credentials_applied"})
            };
            ws.send(Message::Text(
                json!({"type":RESPONSE_TYPE, "payload":{
                    "requestId":request["requestId"],"version":VERSION,"status":"ok","data":data
                }})
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
        }
        let output = timeout(Duration::from_secs(15), result.wait_with_output())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            output.status.success(),
            matches,
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!p.profile.join("auth.json").exists());
    }
}

#[test]
fn standalone_quota_reads_local_windows_without_exposing_credentials_or_provider_payloads() {
    let p = Profile::new(&[
        json!({
            "id":"local","email":"fixture@example.invalid","auth_mode":"oauth",
            "created_at":1,"last_used":2,"usage_updated_at":42,"requires_reauth":true,
            "tokens":{"access_token":"private-access","id_token":"private-id"},
            "quota":{"hourly_percentage":65,"hourly_reset_time":2000000000,
                "hourly_window_minutes":300,"weekly_window_present":false,"weekly_percentage":100,
                "raw_data":{"private":"must-not-print"}}
        }),
        account("key"),
    ]);
    let path = p.data.join("codex_accounts/local.json");
    let before = fs::read(&path).unwrap();
    for (args, expected) in [
        (vec!["quota", "codex"], "cached"),
        (vec!["quota", "codex", "--refresh"], "stale"),
    ] {
        let output = p.run(&args);
        assert!(output.status.success(), "{output:?}");
        let rows: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(rows.len(), 2);
        let local = rows.iter().find(|r| r["accountId"] == "local").unwrap();
        assert_eq!(
            local,
            &json!({
                "platform":"codex","accountId":"local","status":expected,"updatedAt":42,
                "windows":[{"name":"hourly","usedPercent":35,"resetAt":2000000000,"windowMinutes":300}]
            })
        );
        assert!(rows
            .iter()
            .any(|r| r["accountId"] == "key" && r["status"] == "unavailable"));
        for bytes in [&output.stdout, &output.stderr] {
            let text = String::from_utf8_lossy(bytes);
            for secret in [
                "private-access",
                "private-id",
                "fixture-key",
                "must-not-print",
            ] {
                assert!(!text.contains(secret));
            }
        }
    }
    assert_eq!(before, fs::read(path).unwrap());
    assert!(!p.profile.join("auth.json").exists());
}

#[test]
fn standalone_quota_includes_all_supported_catalogs_and_normalizes_resets() {
    let p = Profile::new(&[]);
    let seed = |name: &str, mut row: Value| {
        row["created_at"] = json!(1);
        row["last_used"] = json!(2);
        fs::create_dir_all(p.data.join(name)).unwrap();
        let id = row["id"].as_str().unwrap();
        fs::write(
            p.data.join(name).join(format!("{id}.json")),
            row.to_string(),
        )
        .unwrap();
        fs::write(
            p.data.join(format!("{name}.json")),
            json!({"version":"1.0","accounts":[row]}).to_string(),
        )
        .unwrap();
    };
    seed(
        "cursor_accounts",
        json!({
            "id":"cursor1","email":"a@example.invalid","access_token":"private-cursor",
            "cursor_usage_raw":{"billingCycleEnd":2000000000000_i64,"individualUsage":{"plan":{"totalPercentUsed":35}}}
        }),
    );
    seed(
        "github_copilot_accounts",
        json!({
            "id":"gh1","github_login":"test","github_id":1,"github_access_token":"private-github",
            "copilot_token":"private-copilot","copilot_quota_reset_date":"2033-05-18T03:33:20Z",
            "copilot_quota_snapshots":{"premium_interactions":{"entitlement":100,"percent_remaining":65}}
        }),
    );
    seed(
        "accounts",
        json!({
            "id":"ag1","email":"a@example.invalid",
            "token":{"access_token":"private-ag","refresh_token":"private-refresh","token_type":"Bearer","expires_in":1,"expiry_timestamp":1},
            "quota":{"last_updated":1,"models":[{"name":"model","percentage":65,"reset_time":"2033-05-18T03:33:20Z"}]}
        }),
    );
    let output = p.run(&["quota"]);
    assert!(output.status.success(), "{output:?}");
    let rows: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(!String::from_utf8_lossy(&output.stdout).contains("private-"));
    for (row, platform) in rows.iter().zip(["cursor", "copilot", "antigravity"]) {
        assert_eq!(row["platform"], platform);
        assert_eq!(row["windows"][0]["usedPercent"], 35);
        assert_eq!(row["windows"][0]["resetAt"], 2000000000);
    }
}
