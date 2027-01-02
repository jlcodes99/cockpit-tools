//! Synchronize private ACP launchers. Independent CLI bindings never receive
//! desktop tokens, including during a rotation of the matching account.
use super::*;
use crate::modules::{codex_native_api::workbuddy_cli, logger};
use extensions::PLATFORM_WORKBUDDY as WB;
use tokio::sync::Notify;

static CHANGED: Notify = Notify::const_new();

pub(crate) fn schedule() {
    CHANGED.notify_one();
}

fn locations() -> Result<Vec<(String, PathBuf)>, String> {
    let mut dirs = vec![("__default__".into(), t3code_account::default_state_dir()?)];
    for profile in t3code_instance::load_instance_store()?.instances {
        dirs.push((
            profile.id,
            t3code_account::state_dir_for_instance_root(Path::new(&profile.user_data_dir)),
        ));
    }
    Ok(dirs)
}

fn read_json(path: &Path) -> Result<Value, String> {
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn managed_root(
    dir: &Path,
    id: &str,
    binding: &PersistedProviderBinding,
    entry: &Value,
) -> Option<PathBuf> {
    if binding.unlinked
        || binding.driver != WB
        || binding.account_id.is_empty()
        || id.is_empty()
        || Path::new(id).file_name()?.to_str()? != id
    {
        return None;
    }
    let root = extensions::cockpit_provider_dir(dir, WB, id);
    if entry.is_null() {
        // Older T3 versions could remove the provider from settings while
        // leaving both Cockpit's binding record and the private token file.
        return (root.join("auth-secret.json").is_file()
            && root.join("binding-meta.json").is_file())
        .then_some(root);
    }
    (entry["driver"].as_str() == extensions::t3_raw_driver_for_platform(WB)
        && entry["config"]["commandArgs"] == json!([root.join("launch.cjs")]))
    .then_some(root)
}

fn unbound(account: &str) -> Value {
    json!({"source":"login-required","domestic":true,"accountId":account})
}

// T3 uses displayName for "Starting …". A label-only change must not
// detach the provider, rotate its generation, or interrupt a running turn.
pub(super) fn update_cli_label(entry: &mut Map<String, Value>, account: Option<&str>) {
    let name = entry
        .get("displayName")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    let label = extensions::default_display_name(WB);
    let next = if name.is_empty() || name == "WorkBuddy" {
        label.to_owned()
    } else if let (Some(suffix), Some(account)) = (name.strip_prefix("WorkBuddy · "), account) {
        // Only migrate the old generated parallel-account label. A custom
        // name that happens to start with WorkBuddy belongs to the user.
        let raw = account.trim();
        let local = raw.split('@').next().unwrap_or(raw).trim();
        if suffix != raw && suffix != local && !(local.chars().count() > 20
            && suffix == format!("{}...", local.chars().take(20).collect::<String>()))
        {
            return;
        }
        format!("{label} · {suffix}")
    } else {
        return;
    };
    entry.insert("displayName".into(), json!(next));
}

fn use_cli_runtime(entry: &mut Value, node: &Value) -> bool {
    if !node.is_string() {
        return false;
    }
    let mut changed = entry["config"]["commandPath"] != *node;
    if changed {
        entry["config"]["commandPath"] = node.clone();
    }
    if let Some(env) = entry.get_mut("environment").and_then(Value::as_array_mut) {
        let len = env.len();
        env.retain(|v| v["name"] != "ELECTRON_RUN_AS_NODE");
        changed |= env.len() != len;
    }
    changed
}

fn project_cli(
    root: &Path,
    account: &str,
    mut next: Value,
    live: bool,
    entry: &mut Value,
) -> Result<bool, String> {
    let meta = read_json(&root.join("binding-meta.json"))?;
    if meta["platform"] != WB || meta["accountId"] != account || next["accountId"] != account {
        return Ok(false);
    }
    let path = root.join("auth-secret.json");
    let launcher = root.join("launch.cjs");
    let mut prior = read_json(&path)?;
    if prior["domestic"] != true || prior["accountId"].as_str().is_some_and(|id| id != account) {
        return Ok(false);
    }
    if entry.is_null() {
        // Never recreate a removed provider or attach it to a new login.
        // Only retire a desktop secret whose two local owner records agree.
        if prior.get("accessToken").is_some() || prior.get("refreshToken").is_some() {
            extensions::write_private_file(&path, &unbound(account).to_string())?;
        }
        return Ok(false);
    }
    if let Some(fields) = entry.as_object_mut() {
        update_cli_label(fields, meta["email"].as_str());
    }
    let pending = prior
        .as_object_mut()
        .and_then(|value| value.remove("reloadPending"))
        .is_some_and(|value| value == true);
    let replace = fs::read_to_string(&launcher).map_err(|e| e.to_string())?
        != extensions::WORKBUDDY_CLI_LAUNCHER;
    let runtime_changed = use_cli_runtime(entry, &next["node"]);
    let changed = runtime_changed || replace || prior != next;
    if replace {
        // The CLI wrapper refuses a desktop-format file. An interrupted
        // migration must never start a CLI with the previous desktop token.
        extensions::write_private_file(&launcher, extensions::WORKBUDDY_CLI_LAUNCHER)?;
    }
    if changed || (pending && !live) {
        if live {
            next["reloadPending"] = json!(true);
        }
        extensions::write_private_file(&path, &next.to_string())?;
    }
    Ok(live && (changed || pending))
}

pub(super) fn sync_files(dir: &Path, running: bool) -> Result<Vec<(String, String)>, String> {
    let bindings = antigravity_proxy::checked_bindings(dir)?;
    if !bindings.values().any(|b| !b.unlinked && b.driver == WB) {
        return Ok(vec![]);
    }
    let original = read_t3_settings_json(dir)?;
    let mut settings = original.clone();
    let mut pending = Vec::new();
    for (id, binding) in bindings {
        let Some(root) = managed_root(dir, &id, &binding, &settings["providerInstances"][&id])
        else {
            continue;
        };
        if settings["providerInstances"]
            .as_object()
            .is_some_and(|rows| !rows.contains_key(&id))
        {
            if project_cli(
                &root,
                &binding.account_id,
                unbound(&binding.account_id),
                false,
                &mut Value::Null,
            )
            .is_err()
            {
                logger::log_warn("[T3 Code] Could not retire the removed provider's desktop login");
            }
            continue;
        }
        let Some(mut entry) = settings["providerInstances"]
            .get(&id)
            .filter(|value| value.is_object())
            .cloned()
        else {
            continue;
        };
        let next = match workbuddy_cli::t3_profile(&binding.account_id) {
            Ok(Some(settings)) => settings,
            Ok(None) => unbound(&binding.account_id),
            Err(_) => {
                logger::log_warn(
                    "[T3 Code] CodeBuddy CLI setup unavailable. Disabling the legacy launcher",
                );
                unbound(&binding.account_id)
            }
        };
        match project_cli(&root, &binding.account_id, next, running, &mut entry) {
            Ok(reload) => {
                settings["providerInstances"][&id] = entry;
                if reload {
                    pending.push((id, binding.account_id));
                }
            }
            Err(_) => logger::log_warn("[T3 Code] Could not update a managed CLI launcher"),
        }
    }
    if settings != original {
        if read_t3_settings_json(dir)? != original {
            return Err("T3 settings changed".into());
        }
        write_t3_settings_json(dir, &settings)?;
    }
    Ok(pending)
}

async fn reload(t3: &str, dir: &Path, id: &str, account: &str) -> Result<bool, String> {
    // Never hold the provider write reservation while a turn is running.
    if live::has_active_runs(dir, id).await? {
        return Ok(true);
    }
    let mut control = live::ProviderControl::connect(t3, dir)
        .await?
        .ok_or("offline")?;
    let Ok(_write) = reserve_provider_write(dir) else {
        return Ok(true);
    };
    let (entry, root) = tokio::task::spawn_blocking({
        let (dir, id, account) = (dir.to_owned(), id.to_owned(), account.to_owned());
        move || {
            let bindings = antigravity_proxy::checked_bindings(&dir)?;
            let binding = bindings
                .get(&id)
                .filter(|b| b.account_id == account)
                .ok_or("changed")?;
            let entry = read_t3_settings_json(&dir)?["providerInstances"][&id].clone();
            let root = managed_root(&dir, &id, binding, &entry).ok_or("changed")?;
            if read_json(&root.join("binding-meta.json"))?["accountId"] != account
                || read_json(&root.join("auth-secret.json"))?["reloadPending"] != true
            {
                return Err("changed".to_owned());
            }
            Ok((entry, root))
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    if live::has_active_runs(dir, id).await? {
        return Ok(true);
    }
    control.detach_by_id(dir, id, WB).await?;
    let current = tokio::task::spawn_blocking({
        let dir = dir.to_owned();
        move || read_t3_settings_json(&dir)
    })
    .await
    .map_err(|e| e.to_string())??;
    if current["providerInstances"][id] != entry {
        return Err("changed".into());
    }
    let generation = control.reload_entry_by_id(id, entry).await?;
    tokio::task::spawn_blocking({
        let (dir, id, account) = (dir.to_owned(), id.to_owned(), account.to_owned());
        move || {
            let (dir, id) = (dir.as_path(), id.as_str());
            let mut bindings = antigravity_proxy::checked_bindings(dir)?;
            let binding = bindings
                .get_mut(id)
                .filter(|b| !b.unlinked && b.driver == WB && b.account_id == account)
                .ok_or("changed")?;
            binding.live_generation = Some(generation);
            write_bindings_file(dir, &bindings)?;
            let path = root.join("auth-secret.json");
            let mut secret = read_json(&path)?;
            secret
                .as_object_mut()
                .ok_or("invalid secret")?
                .remove("reloadPending");
            extensions::write_private_file(&path, &secret.to_string())?;
            Ok::<(), String>(())
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    t3code_app_injection::forget_provider_status(t3, id);
    t3code_app_injection::notify_provider_binding_changed(t3);
    Ok(false)
}

async fn sync_all() -> Result<bool, String> {
    let dirs = tokio::task::spawn_blocking(locations)
        .await
        .map_err(|e| e.to_string())??;
    let mut deferred = false;
    for (t3, dir) in dirs {
        let result = tokio::task::spawn_blocking({
            let (t3, dir) = (t3.clone(), dir.clone());
            move || {
                if !antigravity_proxy::checked_bindings(&dir)?
                    .values()
                    .any(|b| !b.unlinked && b.driver == WB)
                {
                    return Ok(Some(vec![]));
                }
                let running = resolve_t3_running_for_instance(&t3);
                let Ok(_guard) = reserve_provider_write(&dir) else {
                    return Ok(None);
                };
                sync_files(&dir, running).map(Some)
            }
        })
        .await;
        let Ok(Ok(pending)) = result else {
            logger::log_warn("[T3 Code] Could not reconcile CodeBuddy CLI bindings");
            continue;
        };
        let Some(pending) = pending else {
            deferred = true;
            continue;
        };
        for (id, account) in pending {
            match reload(&t3, &dir, &id, &account).await {
                Ok(busy) => deferred |= busy,
                Err(_) => logger::log_warn(
                    "[T3 Code] WorkBuddy ACP reload pending until next sync or launch",
                ),
            }
        }
    }
    Ok(deferred)
}

// Reconcile on startup, binding changes and CLI sign-in. Desktop login
// rotation has no role in an independent CLI session.
pub(crate) async fn run() {
    loop {
        let deferred = match sync_all().await {
            Ok(busy) => busy,
            Err(_) => {
                logger::log_warn("[T3 Code] Could not load CLI provider locations");
                false
            }
        };
        tokio::select! {
            _ = CHANGED.notified() => (),
            _ = tokio::time::sleep(Duration::from_secs(10)), if deferred => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn workbuddy_busy_provider_defers_reload_before_connecting_to_live_control() {
        let dir = tempfile::tempdir().unwrap();
        let db = rusqlite::Connection::open(dir.path().join("statev2.sqlite")).unwrap();
        db.execute_batch("CREATE TABLE orchestration_v2_projection_runs(provider_instance_id TEXT,status TEXT);
            INSERT INTO orchestration_v2_projection_runs VALUES ('wb','running'),('other','waiting');").unwrap();
        assert!(reload("fixture", dir.path(), "wb", "a").await.unwrap());
        db.execute("UPDATE orchestration_v2_projection_runs SET status='completed' WHERE provider_instance_id='wb'",[]).unwrap();
        assert!(!live::has_active_runs(dir.path(), "wb").await.unwrap());
        assert!(live::has_active_runs(dir.path(), "other").await.unwrap());
    }

    #[test]
    fn workbuddy_removed_provider_retires_only_its_own_desktop_token_without_recreation() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let settings = json!({"providerInstances":{"unrelated":{"driver":"external"}}});
        write_t3_settings_json(dir, &settings).unwrap();
        let root = extensions::cockpit_provider_dir(dir, WB, "retired");
        fs::create_dir_all(&root).unwrap();
        let bindings = PersistedBindingsMap::from([(
            "retired".into(),
            PersistedProviderBinding {
                driver: WB.into(),
                account_id: "a".into(),
                ..Default::default()
            },
        )]);
        fs::write(
            bindings_meta_path(dir),
            serde_json::to_vec(&bindings).unwrap(),
        )
        .unwrap();
        let path = root.join("auth-secret.json");
        let meta = root.join("binding-meta.json");
        fs::write(
            &path,
            r#"{"domestic":true,"accessToken":"old","refreshToken":"secret"}"#,
        )
        .unwrap();
        fs::write(&meta, r#"{"platform":"workbuddy","accountId":"another"}"#).unwrap();
        assert!(sync_files(dir, true).unwrap().is_empty());
        assert_eq!(read_json(&path).unwrap()["accessToken"], "old");
        fs::write(&meta, r#"{"platform":"workbuddy","accountId":"a"}"#).unwrap();
        for _ in 0..2 {
            assert!(sync_files(dir, true).unwrap().is_empty());
            assert_eq!(read_json(&path).unwrap(), unbound("a"));
            assert_eq!(read_t3_settings_json(dir).unwrap(), settings);
        }
    }

    #[test]
    fn workbuddy_missing_cli_retires_the_token_and_requires_sign_in() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(
            root.join("binding-meta.json"),
            r#"{"platform":"workbuddy","accountId":"a"}"#,
        )
        .unwrap();
        fs::write(
            root.join("auth-secret.json"),
            r#"{"domestic":true,"accessToken":"old","refreshToken":"secret"}"#,
        )
        .unwrap();
        fs::write(root.join("launch.cjs"), "old wrapper").unwrap();
        assert!(project_cli(root, "a", unbound("a"), true, &mut json!({})).unwrap());
        let data = read_json(&root.join("auth-secret.json")).unwrap();
        assert_eq!(data["source"], "login-required");
        assert!(!data.to_string().contains("Token"));
        assert!(!project_cli(root, "a", unbound("a"), false, &mut json!({})).unwrap());
        assert_eq!(
            read_json(&root.join("auth-secret.json")).unwrap(),
            unbound("a")
        );
    }

    #[test]
    fn workbuddy_stops_using_electron_as_the_host_without_changing_other_t3_settings() {
        let mut entry = json!({"config":{"commandPath":"WorkBuddy","commandArgs":["launch.cjs"]},
            "environment":[{"name":"ELECTRON_RUN_AS_NODE","value":"1"},{"name":"OTHER","value":"keep"}]});
        assert!(!use_cli_runtime(&mut entry, &Value::Null));
        assert!(use_cli_runtime(&mut entry, &json!("node")));
        assert!(!use_cli_runtime(&mut entry, &json!("node")));
        assert_eq!(entry["config"]["commandArgs"], json!(["launch.cjs"]));
        assert_eq!(
            entry["environment"],
            json!([{"name":"OTHER","value":"keep"}])
        );
    }

    #[test]
    fn workbuddy_cli_renames_generated_labels_without_a_runtime_reload_or_a_session_reset() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let cli = json!({"source":"official-cli","domestic":true,"accountId":"a","node":"node"});
        fs::write(root.join("binding-meta.json"),
            r#"{"platform":"workbuddy","accountId":"a","email":"Alex"}"#).unwrap();
        fs::write(root.join("launch.cjs"), extensions::WORKBUDDY_CLI_LAUNCHER).unwrap();
        let secret = root.join("auth-secret.json");
        fs::write(&secret, cli.to_string()).unwrap();
        for (old, expected) in [
            ("WorkBuddy", "CodeBuddy CLI"),
            ("WorkBuddy · Alex", "CodeBuddy CLI · Alex"),
            ("WorkBuddy · Personal", "WorkBuddy · Personal"),
            ("Office", "Office"),
            ("CodeBuddy CLI", "CodeBuddy CLI"),
        ] {
            let mut entry = json!({"displayName": old, "driver":"acpRegistry",
                "config":{"commandPath":"node","commandArgs":["launch.cjs"]},"enabled":true});
            let mut want = entry.clone();
            want["displayName"] = json!(expected);
            for _ in 0..2 {
                assert!(!project_cli(root, "a", cli.clone(), true, &mut entry).unwrap());
                assert_eq!(entry, want);
                assert_eq!(read_json(&secret).unwrap(), cli);
            }
        }
        let mut wrong = json!({"displayName":"WorkBuddy"});
        assert!(!project_cli(root, "b", cli, true, &mut wrong).unwrap());
        assert_eq!(wrong["displayName"], "WorkBuddy");
    }

    #[test]
    fn workbuddy_cli_migration_removes_desktop_tokens_and_preserves_other_bindings() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let secret = root.join("auth-secret.json");
        let launcher = root.join("launch.cjs");
        fs::write(
            root.join("binding-meta.json"),
            r#"{"platform":"workbuddy","accountId":"a"}"#,
        )
        .unwrap();
        fs::write(
            &secret,
            r#"{"domestic":true,"accessToken":"old","cliPath":"old"}"#,
        )
        .unwrap();
        fs::write(&launcher, "old domestic launcher").unwrap();
        let cli = json!({"source":"official-cli","domestic":true,"accountId":"a","home":"test"});
        assert!(!project_cli(root, "b", cli.clone(), true, &mut json!({})).unwrap());
        assert_eq!(read_json(&secret).unwrap()["accessToken"], "old");
        assert!(project_cli(root, "a", cli.clone(), true, &mut json!({})).unwrap());
        assert_eq!(
            fs::read_to_string(&launcher).unwrap(),
            extensions::WORKBUDDY_CLI_LAUNCHER
        );
        assert!(read_json(&secret).unwrap().get("accessToken").is_none());
        assert!(project_cli(root, "a", cli.clone(), true, &mut json!({})).unwrap());
        assert!(!project_cli(root, "a", cli.clone(), false, &mut json!({})).unwrap());
        assert!(!project_cli(root, "a", cli.clone(), true, &mut json!({})).unwrap());
        assert_eq!(read_json(&secret).unwrap(), cli);
    }

    #[test]
    fn workbuddy_only_updates_managed_domestic_bindings() {
        let dir = Path::new("state");
        let root = extensions::cockpit_provider_dir(dir, WB, "provider");
        let mut binding = PersistedProviderBinding {
            driver: WB.into(),
            account_id: "a".into(),
            ..Default::default()
        };
        let mut entry = json!({"driver":extensions::t3_raw_driver_for_platform(WB),"config":{"commandArgs":[root.join("launch.cjs")]}});
        assert_eq!(managed_root(dir, "provider", &binding, &entry), Some(root));
        binding.unlinked = true;
        assert!(managed_root(dir, "provider", &binding, &entry).is_none());
        binding.unlinked = false;
        binding.driver = "workbuddy_ai".into();
        assert!(managed_root(dir, "provider", &binding, &entry).is_none());
        binding.driver = WB.into();
        entry["config"]["commandArgs"] = json!(["other.cjs"]);
        assert!(managed_root(dir, "provider", &binding, &entry).is_none());
        assert!(managed_root(dir, "../provider", &binding, &entry).is_none());
    }
}
