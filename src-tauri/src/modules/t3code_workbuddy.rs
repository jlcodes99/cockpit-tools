//! Project only the access token into the existing private ACP launcher file.
//! The account store and desktop session remain owned by Cockpit and WorkBuddy.
use super::*;
use crate::modules::{logger, workbuddy_account};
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
        || entry["driver"].as_str() != extensions::t3_raw_driver_for_platform(WB)
    {
        return None;
    }
    let root = extensions::cockpit_provider_dir(dir, WB, id);
    (entry["config"]["commandArgs"] == json!([root.join("launch.cjs")])).then_some(root)
}

fn project(root: &Path, account: &str, token: &str, live: bool) -> Result<bool, String> {
    let meta = read_json(&root.join("binding-meta.json"))?;
    if meta["platform"] != WB || meta["accountId"] != account || token.trim().is_empty() {
        return Ok(false);
    }
    let path = root.join("auth-secret.json");
    let mut secret = read_json(&path)?;
    if secret["domestic"] != true {
        return Ok(false);
    }
    let changed = secret["accessToken"] != token;
    let pending = secret["reloadPending"] == true;
    if changed || (pending && !live) {
        secret["accessToken"] = json!(token);
        if live {
            secret["reloadPending"] = json!(true);
        } else if let Some(map) = secret.as_object_mut() {
            map.remove("reloadPending");
        }
        extensions::write_private_file(&path, &secret.to_string())?;
    }
    Ok(live && (changed || pending))
}

pub(super) fn sync_files(dir: &Path, running: bool) -> Result<Vec<(String, String)>, String> {
    let bindings = antigravity_proxy::checked_bindings(dir)?;
    if !bindings.values().any(|b| !b.unlinked && b.driver == WB) {
        return Ok(vec![]);
    }
    let settings = read_t3_settings_json(dir)?;
    let mut pending = Vec::new();
    for (id, binding) in bindings {
        let Some(root) = managed_root(dir, &id, &binding, &settings["providerInstances"][&id])
        else {
            continue;
        };
        let Some(account) = workbuddy_account::renewal::current_for_acp(&binding.account_id) else {
            continue;
        };
        match project(&root, &binding.account_id, &account.access_token, running) {
            Ok(true) => pending.push((id, binding.account_id)),
            Ok(false) => (),
            Err(_) => logger::log_warn("[T3 Code] WorkBuddy ACP credential file update failed"),
        }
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

async fn sync_all() -> Result<(bool, bool), String> {
    let dirs = tokio::task::spawn_blocking(locations)
        .await
        .map_err(|e| e.to_string())??;
    let mut deferred = false;
    let mut watching = false;
    for (t3, dir) in dirs {
        let result = tokio::task::spawn_blocking({
            let (t3, dir) = (t3.clone(), dir.clone());
            move || {
                if !antigravity_proxy::checked_bindings(&dir)?.values().any(|b| !b.unlinked && b.driver == WB) {
                    return Ok((false, Some(vec![])));
                }
                // Keychain and process discovery must not delay foreground provider writes.
                if workbuddy_account::prepare_local_auth_key().is_err() {
                    logger::log_warn("[T3 Code] WorkBuddy desktop credentials unavailable, using Cockpit account");
                }
                let running = resolve_t3_running_for_instance(&t3);
                let Ok(_guard) = reserve_provider_write(&dir) else {
                    return Ok((true,None));
                };
                sync_files(&dir, running).map(|pending| (true,Some(pending)))
            }
        })
        .await;
        let Ok(Ok((bound, pending))) = result else {
            logger::log_warn("[T3 Code] WorkBuddy binding sync deferred");
            continue;
        };
        watching |= bound;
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
    Ok((watching, deferred))
}

// One worker coalesces account updates. Check only the desktop file timestamp
// between events, including when the desktop rotates independently of Cockpit.
pub(crate) async fn run() {
    let mut previous = None;
    let mut dirty = true;
    let mut watching = true;
    loop {
        let stamp = tokio::task::spawn_blocking(|| {
            workbuddy_account::workbuddy_auth_file(None)
                .ok()
                .and_then(|p| fs::metadata(p).ok()?.modified().ok())
        })
        .await
        .ok()
        .flatten();
        let mut deferred = false;
        if dirty || stamp != previous {
            previous = stamp;
            match sync_all().await {
                Ok(state) => (watching, deferred) = state,
                Err(_) => logger::log_warn("[T3 Code] Could not reconcile WorkBuddy bindings"),
            }
        }
        dirty = tokio::select! {
            _ = CHANGED.notified() => true,
            _ = tokio::time::sleep(Duration::from_secs(10)), if watching => deferred,
        };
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
    fn workbuddy_existing_binding_follows_rotation_without_copying_refresh_credentials() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let path = root.join("auth-secret.json");
        fs::write(
            root.join("binding-meta.json"),
            r#"{"platform":"workbuddy","accountId":"a"}"#,
        )
        .unwrap();
        fs::write(
            &path,
            r#"{"domestic":true,"accessToken":"old","cliPath":"fixture"}"#,
        )
        .unwrap();
        assert!(!project(root, "b", "wrong", true).unwrap());
        assert!(!project(root, "a", " ", true).unwrap());
        assert_eq!(read_json(&path).unwrap()["accessToken"], "old");
        assert!(project(root, "a", "new", true).unwrap());
        assert_eq!(
            read_json(&path).unwrap(),
            json!({"domestic":true,"accessToken":"new","cliPath":"fixture","reloadPending":true})
        );
        // A pending live reload survives an interrupted worker. A cold launch
        // consumes the latest file without detaching an unrelated session.
        assert!(project(root, "a", "new", true).unwrap());
        assert!(!project(root, "a", "new", false).unwrap());
        assert!(!project(root, "a", "new", true).unwrap());
        assert!(!project(root, "a", "newest", false).unwrap());
        assert_eq!(
            read_json(&path).unwrap(),
            json!({"domestic":true,"accessToken":"newest","cliPath":"fixture"})
        );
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
