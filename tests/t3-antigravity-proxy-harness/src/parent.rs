use super::super::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map};
use std::sync::Arc;

#[path = "../../../src-tauri/src/modules/t3code_antigravity_proxy_env.rs"]
pub(super) mod antigravity_proxy_env;
#[path = "../../../src-tauri/src/modules/t3code_antigravity_proxy.rs"]
pub(super) mod integration;

const DRIVER_ANTIGRAVITY: &str = "antigravity";
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedProviderBinding {
    driver: String,
    account_id: String,
    updated_at: i64,
    #[serde(default)]
    unlinked: bool,
    #[serde(default)]
    verified_cache: Option<Value>,
    #[serde(default)]
    live_generation: Option<String>,
    #[serde(default)]
    proxy_environment: Option<String>,
    #[serde(default)]
    proxy_environment_recovery: Vec<String>,
}
type PersistedBindingsMap = HashMap<String, PersistedProviderBinding>;
fn bindings_meta_path(dir: &Path) -> PathBuf {
    dir.join("fixture-bindings.json")
}
fn settings_path(dir: &Path) -> PathBuf {
    dir.join("fixture-settings.json")
}
fn read_t3_settings_json(dir: &Path) -> Result<Value, String> {
    serde_json::from_str(&std::fs::read_to_string(settings_path(dir)).map_err(|_| "fixture read")?)
        .map_err(|_| "fixture parse".into())
}
fn write_t3_settings_json(dir: &Path, value: &Value) -> Result<(), String> {
    event(Event::Offline("settings".into()));
    raw_settings(dir, value);
    Ok(())
}
fn load_persisted_bindings(dir: &Path) -> PersistedBindingsMap {
    std::fs::read_to_string(bindings_meta_path(dir))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}
fn save_persisted_bindings(dir: &Path, bindings: &PersistedBindingsMap) -> Result<(), String> {
    event(Event::Metadata("__all__".into()));
    raw_bindings(dir, bindings);
    Ok(())
}
fn save_provider_binding(
    dir: &Path,
    id: &str,
    binding: PersistedProviderBinding,
) -> Result<(), String> {
    event(Event::Metadata(id.into()));
    if access(|m| {
        m.metadata_calls += 1;
        if m.metadata_fail_at == Some(m.metadata_calls) {
            return true;
        }
        if m.metadata_failures > 0 {
            m.metadata_failures -= 1;
            true
        } else {
            false
        }
    }) {
        return Err("mock metadata write failed".into());
    }
    let mut bindings = load_persisted_bindings(dir);
    bindings.insert(id.into(), binding);
    raw_bindings(dir, &bindings);
    Ok(())
}
fn persist_provider_entry(
    dir: &Path,
    id: &str,
    entry: Value,
    binding: Option<PersistedProviderBinding>,
) -> Result<(), String> {
    // Parent persistence is a mocked boundary, not a claimed test of
    // the production parent's atomic file transaction implementation.
    event(Event::Offline(id.into()));
    if let Some(binding) = binding {
        save_provider_binding(dir, id, binding)?;
    }
    let mut settings = read_t3_settings_json(dir)?;
    settings["providerInstances"][id] = entry;
    raw_settings(dir, &settings);
    Ok(())
}
fn reserve_provider_write(_: &Path) -> Result<Arc<()>, String> {
    Ok(Arc::new(()))
}
fn resolve_t3_running_for_instance(id: &str) -> bool {
    access(|m| m.running.contains(id))
}
struct Provider {
    instance_id: String,
    driver: String,
}
struct Workspace {
    provider_instances: Vec<Provider>,
}
fn get_provider_workspace(id: Option<&str>) -> Result<Workspace, String> {
    let id = id.unwrap_or("__default__");
    let dir = access(|m| {
        if id == "__default__" {
            m.default_dir.clone()
        } else {
            m.instances
                .iter()
                .find(|instance| instance.id == id)
                .map(|instance| PathBuf::from(&instance.user_data_dir))
                .unwrap()
        }
    });
    let settings = read_t3_settings_json(&dir)?;
    Ok(Workspace {
        provider_instances: settings["providerInstances"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(id, row)| Provider {
                instance_id: id.clone(),
                driver: row["driver"].as_str().unwrap().into(),
            })
            .collect(),
    })
}
mod live {
    use super::*;
    fn message(code: &str) -> String {
        code.to_owned()
    }
    include!(concat!(env!("OUT_DIR"), "/real_live_generation.rs"));
    pub(super) fn generation_key() -> &'static str {
        GENERATION_ENV
    }
    pub(super) struct ProviderControl {
        dir: PathBuf,
    }
    impl ProviderControl {
        pub(super) async fn connect(id: &str, dir: &Path) -> Result<Option<Self>, String> {
            event(Event::Connect(id.into()));
            if access(|m| m.connect_fails) {
                return Err("mock control failed".into());
            }
            Ok(Some(Self {
                dir: dir.to_owned(),
            }))
        }
        pub(super) async fn prepare_switch(
            &mut self,
            _: &Path,
            provider: &Provider,
        ) -> Result<(), String> {
            event(Event::WaitStart(provider.instance_id.clone()));
            tokio::task::yield_now().await;
            if access(|m| m.wait_fails) {
                return Err("mock wait failed".into());
            }
            event(Event::WaitDone(provider.instance_id.clone()));
            Ok(())
        }
        pub(super) async fn reload_entry_by_id(
            &mut self,
            id: &str,
            entry: Value,
        ) -> Result<String, String> {
            event(Event::Reload(id.into(), entry.clone()));
            let generation = access(|m| {
                format!(
                    "mock-generation-{}",
                    m.events
                        .iter()
                        .filter(|event| matches!(event, Event::Reload(_, _)))
                        .count()
                )
            });
            let expected_enabled = entry["enabled"] != false;
            let entry = with_generation(entry, &generation)?;
            assert!(has_generation(&entry, &generation));
            let mut settings = read_t3_settings_json(&self.dir)?;
            settings["providerInstances"][id] = entry;
            raw_settings(&self.dir, &settings);
            if access(|m| {
                if m.reload_failures > 0 {
                    m.reload_failures -= 1;
                    true
                } else {
                    false
                }
            }) {
                // Simulates T3 accepting the settings before RPC ack loss.
                return Err("mock acknowledgement lost".into());
            }
            let saved = read_t3_settings_json(&self.dir)?;
            if acknowledges_generation(&saved["providerInstances"][id], &generation, expected_enabled) {
                Ok(generation)
            } else {
                Err("mock acknowledgement rejected".into())
            }
        }
    }
}
pub(crate) mod t3code_account {
    use super::*;
    pub fn default_state_dir() -> Result<PathBuf, String> {
        Ok(access(|m| m.default_dir.clone()))
    }
    pub fn state_dir_for_instance_root(root: &Path) -> PathBuf {
        root.to_owned()
    }
}
pub(crate) mod t3code_app_injection {
    pub fn forget_provider_status(_: &str, id: &str) {
        crate::event(crate::Event::Invalidate(id.into()));
    }
}
pub(crate) mod t3code_instance {
    #[derive(Clone)]
    pub struct Instance {
        pub id: String,
        pub user_data_dir: String,
    }
    pub struct Store {
        pub instances: Vec<Instance>,
    }
    pub fn load_instance_store() -> Result<Store, String> {
        Ok(Store {
            instances: crate::access(|m| m.instances.clone()),
        })
    }
}
fn raw_settings(dir: &Path, settings: &Value) {
    std::fs::write(settings_path(dir), serde_json::to_vec(settings).unwrap()).unwrap();
}
fn raw_bindings(dir: &Path, bindings: &PersistedBindingsMap) {
    std::fs::write(
        bindings_meta_path(dir),
        serde_json::to_vec(bindings).unwrap(),
    )
    .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::MutexGuard;
    struct Fixture {
        dir: PathBuf,
        _serial: MutexGuard<'static, ()>,
    }
    fn new_dir() -> PathBuf {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "cockpit-t3-proxy-fixture-{}-{timestamp}-{id}",
            std::process::id()
        ));
        std::fs::create_dir(&dir).unwrap();
        dir
    }
    fn provider(driver: &str) -> Value {
        json!({"driver":driver,"enabled":true,"config":{"keep":"unchanged"},"custom":{"ref":"unrelated"}})
    }
    fn binding(driver: &str, account: &str) -> PersistedProviderBinding {
        PersistedProviderBinding {
            driver: driver.into(),
            account_id: account.into(),
            ..Default::default()
        }
    }
    impl Fixture {
        fn new() -> Self {
            static SERIAL: Mutex<()> = Mutex::new(());
            let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
            let dir = new_dir();
            access(|m| {
                *m = Mocks {
                    default_dir: dir.clone(),
                    ..Default::default()
                }
            });
            raw_settings(
                &dir,
                &json!({"providerInstances":{"ag":provider("antigravity"),"codex":provider("codex"),"claude":provider("claudeAgent")},"other":"keep"}),
            );
            raw_bindings(
                &dir,
                &HashMap::from([("ag".into(), binding("antigravity", "a"))]),
            );
            Self {
                dir,
                _serial: guard,
            }
        }
        fn entry(&self) -> Map<String, Value> {
            read_t3_settings_json(&self.dir).unwrap()["providerInstances"]["ag"]
                .as_object()
                .unwrap()
                .clone()
        }
        fn commit(&self, account: &str, prepared: &integration::Prepared) {
            let mut settings = read_t3_settings_json(&self.dir).unwrap();
            let row = settings["providerInstances"]["ag"].as_object_mut().unwrap();
            if let Some(env) = &prepared.environment {
                row.insert("environment".into(), env.clone());
            } else {
                row.remove("environment");
            }
            raw_settings(&self.dir, &settings);
            let mut bindings = load_persisted_bindings(&self.dir);
            let mut saved = binding("antigravity", account);
            saved.proxy_environment = prepared.sealed_state.clone();
            bindings.insert("ag".into(), saved);
            raw_bindings(&self.dir, &bindings);
        }
        fn running(&self) {
            access(|m| {
                m.running.insert("__default__".into());
            });
        }
    }
    fn manage(account: &str) {
        access(|m| {
            m.managed.insert(account.into());
        });
    }
    fn reset_events() {
        access(|m| m.events.clear());
    }
    fn events() -> Vec<Event> {
        access(|m| m.events.clone())
    }
    fn strip_control_generation(mut settings: Value) -> Value {
        for row in settings["providerInstances"]
            .as_object_mut()
            .unwrap()
            .values_mut()
        {
            if let Some(rows) = row.get_mut("environment").and_then(Value::as_array_mut) {
                rows.retain(|value| value["name"] != live::generation_key());
                if rows.is_empty() {
                    row.as_object_mut().unwrap().remove("environment");
                }
            }
        }
        settings
    }
    fn reloads() -> Vec<(String, Value)> {
        events()
            .into_iter()
            .filter_map(|event| {
                if let Event::Reload(id, value) = event {
                    Some((id, value))
                } else {
                    None
                }
            })
            .collect()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn command_transaction_success_does_not_invoke_rollback() {
        let calls = std::cell::Cell::new(0);
        let result = integration::sync_binding_or_rollback(async { Ok(()) }, || {
            calls.set(calls.get() + 1);
            async { Ok(()) }
        })
        .await;
        assert!(result.is_ok());
        assert_eq!(calls.get(), 0);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn command_transaction_busy_or_error_rolls_back_once_without_disclosing_inputs() {
        for private in [
            "switchBusy: http://username:private-password@private-host",
            "original-account-secret-ref",
        ] {
            let calls = std::cell::Cell::new(0);
            let result =
                integration::sync_binding_or_rollback(async { Err(private.to_owned()) }, || {
                    calls.set(calls.get() + 1);
                    async { Ok(()) }
                })
                .await
                .unwrap_err();
            assert_eq!(calls.get(), 1);
            assert!(result.starts_with("T3_ANTIGRAVITY_PROXY_SYNC_FAILED:"));
            assert!(!result.contains(private));
            assert!(!result.contains("private-password"));
            assert!(!result.contains("private-host"));
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn command_transaction_rollback_failure_returns_distinct_critical_code() {
        let calls = std::cell::Cell::new(0);
        let result = integration::sync_binding_or_rollback(
            async { Err("private-sync-input".into()) },
            || {
                calls.set(calls.get() + 1);
                async { Err("private-rollback-secret".into()) }
            },
        )
        .await
        .unwrap_err();
        assert_eq!(calls.get(), 1);
        assert!(result.starts_with("T3_ANTIGRAVITY_PROXY_ROLLBACK_FAILED:"));
        assert!(!result.contains("private-sync-input"));
        assert!(!result.contains("private-rollback-secret"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn prepare_default_inheritance_creates_neither_env_nor_snapshot() {
        let fixture = Fixture::new();
        let entry = fixture.entry();
        let prepared = integration::prepare(&fixture.dir, "ag", "a", &entry)
            .await
            .unwrap();
        assert!(prepared.environment.is_none());
        assert!(prepared.sealed_state.is_none());
        assert!(prepared.overrides.is_none());
        assert!(!entry.contains_key("environment"));
        assert!(events()
            .iter()
            .all(|event| !matches!(event, Event::Pairs | Event::Seal | Event::Resolve(_))));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn prepare_clear_restores_absent_environment_not_null() {
        let fixture = Fixture::new();
        manage("a");
        let first = integration::prepare(&fixture.dir, "ag", "a", &fixture.entry())
            .await
            .unwrap();
        fixture.commit("a", &first);
        access(|m| {
            m.managed.remove("a");
        });
        let clear = integration::prepare(&fixture.dir, "ag", "a", &fixture.entry())
            .await
            .unwrap();
        assert!(clear.environment.is_none());
        assert!(clear.sealed_state.is_none());
        fixture.commit("a", &clear);
        assert!(!fixture.entry().contains_key("environment"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn prepare_projects_actual_common_pairs_and_reuses_opaque_snapshot() {
        let fixture = Fixture::new();
        manage("a");
        let mut entry = fixture.entry();
        entry.insert(
            "environment".into(),
            json!([{"name":"HTTP_PROXY","value":{"secretRef":"original-private"}}]),
        );
        let before = entry.clone();
        let first = integration::prepare(&fixture.dir, "ag", "a", &entry)
            .await
            .unwrap();
        assert_eq!(entry, before);
        assert_eq!(first.overrides.as_ref().unwrap().len(), 8);
        assert!(first.overrides.as_ref().unwrap().iter()
            .filter(|(key, _)| !key.eq_ignore_ascii_case("NO_PROXY"))
            .all(|(_, value)| value == "http://127.0.0.1:41000"));
        let rows = first.environment.as_ref().unwrap().as_array().unwrap();
        assert!(rows.iter().any(|row| row["name"] == "NO_PROXY"
            && row["value"] == "127.0.0.1,127.0.0.0/8,localhost,::1,::1/128"));
        let sealed = first.sealed_state.as_ref().unwrap();
        assert!(sealed.starts_with("mock-opaque-sealed-"));
        assert!(!sealed.contains("original-private"));
        let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
        settings["providerInstances"]["ag"] = Value::Object(entry);
        raw_settings(&fixture.dir, &settings);
        fixture.commit("a", &first);
        let second = integration::prepare(&fixture.dir, "ag", "a", &fixture.entry())
            .await
            .unwrap();
        assert_eq!(second.environment, first.environment);
        assert_eq!(second.sealed_state, first.sealed_state);
        assert_eq!(access(|m| m.seal_count), 1);
        let raw = std::fs::read_to_string(bindings_meta_path(&fixture.dir)).unwrap();
        assert!(!raw.contains("original-private"));
        assert!(!raw.contains("127.0.0.1"));
        assert!(integration::is_current(&fixture.dir, "ag", "a")
            .await
            .unwrap());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn prepare_switch_account_keeps_first_baseline_then_clear_restores_it() {
        let fixture = Fixture::new();
        manage("a");
        manage("b");
        access(|m| {
            m.endpoint
                .insert("mock-antigravity:b".into(), "socks5h://127.0.0.1:42000".into());
        });
        let mut entry = fixture.entry();
        entry.insert("environment".into(),json!([{"name":"HTTPS_PROXY","value":{"secretRef":"baseline-secret"}},{"name":"KEEP","value":"original"}]));
        let original = entry.clone();
        let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
        settings["providerInstances"]["ag"] = Value::Object(entry.clone());
        raw_settings(&fixture.dir, &settings);
        let first = integration::prepare(&fixture.dir, "ag", "a", &entry)
            .await
            .unwrap();
        fixture.commit("a", &first);
        let second = integration::prepare(&fixture.dir, "ag", "b", &fixture.entry())
            .await
            .unwrap();
        assert_ne!(second.sealed_state, first.sealed_state);
        assert!(second
            .environment
            .as_ref()
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "HTTPS_PROXY" && row["value"] == "http://127.0.0.1:42000"));
        fixture.commit("b", &second);
        access(|m| {
            m.managed.remove("b");
        });
        let cleared = integration::prepare(&fixture.dir, "ag", "b", &fixture.entry())
            .await
            .unwrap();
        assert!(cleared.sealed_state.is_none());
        assert!(cleared.overrides.is_none());
        fixture.commit("b", &cleared);
        assert_eq!(fixture.entry(), original);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn resolver_listener_and_sealing_errors_never_become_unproxied_success() {
        let fixture = Fixture::new();
        manage("a");
        let entry = fixture.entry();
        access(|m| m.resolver_fails = true);
        assert!(integration::prepare(&fixture.dir, "ag", "a", &entry)
            .await
            .is_err());
        access(|m| {
            m.resolver_fails = false;
            m.listener_fails = true;
        });
        assert!(integration::prepare(&fixture.dir, "ag", "a", &entry)
            .await
            .is_err());
        access(|m| {
            m.listener_fails = false;
            m.seal_fails = true;
        });
        assert!(integration::prepare(&fixture.dir, "ag", "a", &entry)
            .await
            .is_err());
        assert!(!fixture.entry().contains_key("environment"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn sync_account_changes_only_matching_linked_antigravity_bindings() {
        let fixture = Fixture::new();
        manage("a");
        let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
        settings["providerInstances"]["other"] = provider("antigravity");
        settings["providerInstances"]["unlinked"] = provider("antigravity");
        let before = settings.clone();
        raw_settings(&fixture.dir, &settings);
        let mut bindings = load_persisted_bindings(&fixture.dir);
        bindings.insert("other".into(), binding("antigravity", "other-account"));
        let mut unlinked = binding("antigravity", "a");
        unlinked.unlinked = true;
        bindings.insert("unlinked".into(), unlinked);
        bindings.insert("codex".into(), binding("codex", "a"));
        bindings.insert("claude".into(), binding("claudeAgent", "a"));
        raw_bindings(&fixture.dir, &bindings);
        integration::sync_account("a").await.unwrap();
        let after = read_t3_settings_json(&fixture.dir).unwrap();
        assert!(after["providerInstances"]["ag"]["environment"].is_array());
        for id in ["other", "unlinked", "codex", "claude"] {
            assert_eq!(
                after["providerInstances"][id],
                before["providerInstances"][id]
            );
        }
        assert_eq!(after["other"], before["other"]);
        assert!(reloads().is_empty());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn stable_entry_node_change_does_not_reload_or_reseal_live_provider() {
        let fixture = Fixture::new();
        manage("a");
        let first = integration::prepare(&fixture.dir, "ag", "a", &fixture.entry())
            .await
            .unwrap();
        fixture.commit("a", &first);
        fixture.running();
        reset_events();
        integration::sync_account("a").await.unwrap();
        assert!(reloads().is_empty());
        assert!(events()
            .iter()
            .any(|event| matches!(event, Event::Resolve(_))));
        assert!(events().iter().all(|event| !matches!(
            event,
            Event::Seal | Event::WaitStart(_) | Event::Metadata(_) | Event::Offline(_)
        )));
        assert_eq!(access(|m| m.seal_count), 1);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn live_clear_waits_for_active_run_and_preserves_only_control_generation() {
        let fixture = Fixture::new();
        manage("a");
        let first = integration::prepare(&fixture.dir, "ag", "a", &fixture.entry())
            .await
            .unwrap();
        fixture.commit("a", &first);
        fixture.running();
        access(|m| {
            m.managed.remove("a");
        });
        reset_events();
        integration::sync_account("a").await.unwrap();
        let log = events();
        let started = log
            .iter()
            .position(|event| matches!(event,Event::WaitStart(id) if id=="ag"))
            .unwrap();
        let finished = log
            .iter()
            .position(|event| matches!(event,Event::WaitDone(id) if id=="ag"))
            .unwrap();
        let reloaded = log
            .iter()
            .position(|event| matches!(event,Event::Reload(id,_) if id=="ag"))
            .unwrap();
        assert!(started < finished && finished < reloaded);
        assert!(!reloads()[0]
            .1
            .as_object()
            .unwrap()
            .contains_key("environment"));
        let remaining = fixture.entry()["environment"].as_array().unwrap().clone();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0]["name"], live::generation_key());
        assert!(load_persisted_bindings(&fixture.dir)["ag"]
            .proxy_environment
            .is_none());
        assert!(log.iter().all(|event| !matches!(event, Event::Offline(_))));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn metadata_save_failure_attempts_live_rollback() {
        let fixture = Fixture::new();
        manage("a");
        fixture.running();
        let before = read_t3_settings_json(&fixture.dir).unwrap();
        access(|m| m.metadata_fail_at = Some(2));
        assert!(integration::sync_account("a").await.is_err());
        let reloads = reloads();
        assert_eq!(reloads.len(), 2);
        assert!(reloads[0].1["environment"].is_array());
        assert_eq!(reloads[1].1, before["providerInstances"]["ag"]);
        assert_eq!(
            strip_control_generation(read_t3_settings_json(&fixture.dir).unwrap()),
            before
        );
        access(|m| {
            m.managed.remove("a");
        });
        let cleared = integration::prepare(&fixture.dir, "ag", "a", &fixture.entry())
            .await
            .unwrap();
        let remaining = cleared.environment.as_ref().unwrap().as_array().unwrap();
        assert!(remaining
            .iter()
            .all(|row| row["name"] == live::generation_key()));
        assert!(cleared.sealed_state.is_none());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn acknowledgement_loss_attempts_rollback_with_write_ahead_metadata() {
        let fixture = Fixture::new();
        manage("a");
        fixture.running();
        let before = read_t3_settings_json(&fixture.dir).unwrap();
        access(|m| m.reload_failures = 1);
        assert!(integration::sync_account("a").await.is_err());
        assert_eq!(reloads().len(), 2);
        assert_eq!(
            strip_control_generation(read_t3_settings_json(&fixture.dir).unwrap()),
            before
        );
        let log = events();
        let metadata = log
            .iter()
            .position(|event| matches!(event, Event::Metadata(_)))
            .unwrap();
        let reload = log
            .iter()
            .position(|event| matches!(event, Event::Reload(_, _)))
            .unwrap();
        assert!(metadata < reload);
    }

    #[test]
    fn live_acknowledgement_requires_generation_and_requested_effective_enabled_flag() {
        for expected_enabled in [true, false] {
            for enabled in [None, Some(true), Some(false)] {
                let mut saved = json!({"driver": "antigravity"});
                if let Some(enabled) = enabled {
                    saved["enabled"] = json!(enabled);
                }
                let saved = live::with_generation(saved, "accepted-generation").unwrap();
                assert_eq!(live::acknowledges_generation(&saved, "accepted-generation", expected_enabled),
                    enabled.unwrap_or(true) == expected_enabled);
                assert!(!live::acknowledges_generation(&saved, "wrong-generation", expected_enabled));
            }
        }
        assert!(!live::acknowledges_generation(&json!({}), "accepted-generation", true));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn project_enabled_globally_disabled_provider_uses_live_reconciliation() {
        let fixture = Fixture::new();
        manage("a");
        fixture.running();
        let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
        settings["providerInstances"]["ag"]["enabled"] = json!(false);
        settings["projectSettingsOverrides"] = json!({
            "synthetic-project": {"providerInstances": {"ag": {"enabled": true, "model": "keep-model"}}}
        });
        raw_settings(&fixture.dir, &settings);
        reset_events();
        integration::sync_account("a").await.unwrap();
        let log = events();
        let wait = log.iter().position(|event| matches!(event, Event::WaitDone(id) if id == "ag")).unwrap();
        let reload = log.iter().position(|event| matches!(event, Event::Reload(id, _) if id == "ag")).unwrap();
        assert!(wait < reload);
        assert!(log.iter().all(|event| !matches!(event, Event::Offline(_))));
        let after = read_t3_settings_json(&fixture.dir).unwrap();
        assert_eq!(after["providerInstances"]["ag"]["enabled"], json!(false));
        assert_eq!(after["projectSettingsOverrides"], settings["projectSettingsOverrides"]);
        for id in ["codex", "claude"] {
            assert_eq!(after["providerInstances"][id], settings["providerInstances"][id]);
        }
        assert!(load_persisted_bindings(&fixture.dir)["ag"].live_generation.is_some());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn project_enabled_globally_disabled_provider_wait_failure_never_writes_offline() {
        let fixture = Fixture::new();
        manage("a");
        fixture.running();
        let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
        settings["providerInstances"]["ag"]["enabled"] = json!(false);
        settings["projectSettingsOverrides"] = json!({
            "synthetic-project": {"providerInstances": {"ag": {"enabled": true}}}
        });
        raw_settings(&fixture.dir, &settings);
        access(|m| m.wait_fails = true);
        let metadata = std::fs::read(bindings_meta_path(&fixture.dir)).unwrap();
        reset_events();
        assert!(integration::sync_account("a").await.is_err());
        assert!(reloads().is_empty());
        assert_eq!(read_t3_settings_json(&fixture.dir).unwrap(), settings);
        assert_eq!(std::fs::read(bindings_meta_path(&fixture.dir)).unwrap(), metadata);
        assert!(events().iter().all(|event| !matches!(event, Event::Offline(_))));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn active_run_wait_failure_does_not_reload_or_write_offline_settings() {
        let fixture = Fixture::new();
        manage("a");
        fixture.running();
        access(|m| m.wait_fails = true);
        let before = read_t3_settings_json(&fixture.dir).unwrap();
        assert!(integration::sync_account("a").await.is_err());
        assert!(reloads().is_empty());
        assert_eq!(read_t3_settings_json(&fixture.dir).unwrap(), before);
        assert!(events()
            .iter()
            .all(|event| !matches!(event, Event::Offline(_))));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn offline_failure_disables_only_bound_antigravity_and_keeps_other_fields() {
        let fixture = Fixture::new();
        manage("a");
        access(|m| m.listener_fails = true);
        let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
        settings["providerInstances"]["unbound"] = provider("antigravity");
        raw_settings(&fixture.dir, &settings);
        integration::before_launch("__default__", &fixture.dir)
            .await
            .unwrap();
        let mut expected = settings;
        expected["providerInstances"]["ag"]["enabled"] = json!(false);
        assert_eq!(read_t3_settings_json(&fixture.dir).unwrap(), expected);
        assert!(events().iter().any(|event| matches!(event, Event::Warning)));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn corrupt_metadata_aborts_launch_without_guessing_ownership_or_writing_settings() {
        let fixture = Fixture::new();
        let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
        settings["providerInstances"]["ag2"] = provider("antigravity");
        raw_settings(&fixture.dir, &settings);
        std::fs::write(bindings_meta_path(&fixture.dir), b"not JSON").unwrap();
        assert!(integration::before_launch("__default__", &fixture.dir)
            .await
            .is_err());
        assert_eq!(read_t3_settings_json(&fixture.dir).unwrap(), settings);
        assert!(events()
            .iter()
            .all(|event| !matches!(event, Event::Offline(_) | Event::Metadata(_))));
        assert!(events()
            .iter()
            .all(|event| !matches!(event, Event::Resolve(_) | Event::Reload(_, _))));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn running_before_launch_failure_is_error_without_offline_quarantine_write() {
        let fixture = Fixture::new();
        manage("a");
        fixture.running();
        access(|m| m.listener_fails = true);
        let mut before = read_t3_settings_json(&fixture.dir).unwrap();
        before["projectSettingsOverrides"] = json!({
            "project-a":{"providerInstances":{"ag":{"enabled":true,"model":"keep-ag"},"codex":{"enabled":true,"model":"keep-codex"}},"custom":["keep"]},
            "project-b":{"providerInstances":{"ag":{"enabled":false,"custom":"keep-false"}}}
        });
        raw_settings(&fixture.dir, &before);
        assert!(integration::before_launch("__default__", &fixture.dir)
            .await
            .is_err());
        assert_eq!(read_t3_settings_json(&fixture.dir).unwrap(), before);
        assert!(events()
            .iter()
            .all(|event| !matches!(event, Event::Offline(_))));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn invalid_sealed_snapshot_fails_closed_without_resolver_or_mutation() {
        let fixture = Fixture::new();
        manage("a");
        let mut bindings = load_persisted_bindings(&fixture.dir);
        bindings.get_mut("ag").unwrap().proxy_environment = Some("mock-corrupted".into());
        raw_bindings(&fixture.dir, &bindings);
        let entry = fixture.entry();
        let result = integration::prepare(&fixture.dir, "ag", "a", &entry).await;
        assert!(result.is_err());
        assert_eq!(fixture.entry(), entry);
        assert!(events().iter().all(|event| !matches!(
            event,
            Event::Resolve(_) | Event::Reload(_, _) | Event::Offline(_)
        )));
        integration::before_launch("__default__", &fixture.dir)
            .await
            .unwrap();
        assert_eq!(fixture.entry()["enabled"], json!(false));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn initial_write_ahead_failure_prevents_any_live_publish() {
        let fixture = Fixture::new();
        manage("a");
        fixture.running();
        let before = read_t3_settings_json(&fixture.dir).unwrap();
        access(|m| m.metadata_failures = 1);
        assert!(integration::sync_account("a").await.is_err());
        assert!(reloads().is_empty());
        assert_eq!(read_t3_settings_json(&fixture.dir).unwrap(), before);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn write_ahead_recovery_selects_old_or_new_snapshot_after_interrupted_switch() {
        for accepted in [false, true] {
            let fixture = Fixture::new();
            manage("a");
            manage("b");
            access(|m| {
                m.endpoint
                    .insert("mock-antigravity:b".into(), "socks5h://127.0.0.1:42000".into());
            });
            let mut original = fixture.entry();
            original.insert("environment".into(),json!([{"name":"HTTP_PROXY","value":{"secretRef":"original-baseline"}},{"name":"KEEP","value":"untouched"}]));
            let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
            settings["providerInstances"]["ag"] = Value::Object(original.clone());
            raw_settings(&fixture.dir, &settings);
            let first = integration::prepare(&fixture.dir, "ag", "a", &original)
                .await
                .unwrap();
            fixture.commit("a", &first);
            let previous = fixture.entry();
            let second = integration::prepare(&fixture.dir, "ag", "b", &previous)
                .await
                .unwrap();
            let mut desired = binding("antigravity", "b");
            desired.proxy_environment = second.sealed_state.clone();
            desired.live_generation = Some("old".into());
            let staged =
                integration::stage_binding(&fixture.dir, "ag", &previous, desired).unwrap();
            assert_eq!(
                staged.proxy_environment_recovery,
                vec![first.sealed_state.clone().unwrap()]
            );
            assert_eq!(staged.live_generation.as_deref(), Some("old"));
            save_provider_binding(&fixture.dir, "ag", staged.clone()).unwrap();
            if accepted {
                let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
                settings["providerInstances"]["ag"]["environment"] =
                    second.environment.clone().unwrap();
                raw_settings(&fixture.dir, &settings);
            }
            access(|m| {
                m.managed.remove("b");
            });
            let prepared = integration::prepare(&fixture.dir, "ag", "b", &fixture.entry())
                .await
                .unwrap();
            assert_eq!(prepared.environment, original.get("environment").cloned());
            assert!(prepared.sealed_state.is_none());
            let mut actual = fixture.entry();
            integration::clear_owned(&fixture.dir, "ag", &mut actual).unwrap();
            assert_eq!(actual, original);
            // Candidate must survive until an explicit successful finish.
            assert_eq!(
                load_persisted_bindings(&fixture.dir)["ag"]
                    .proxy_environment_recovery
                    .len(),
                1
            );
            assert!(integration::finish_binding(staged)
                .proxy_environment_recovery
                .is_empty());
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn clearing_stages_the_old_snapshot_until_ack_and_clear_owned_survives_unlink_rebind() {
        let fixture = Fixture::new();
        manage("a");
        let original = fixture.entry();
        let first = integration::prepare(&fixture.dir, "ag", "a", &original)
            .await
            .unwrap();
        fixture.commit("a", &first);
        let previous = fixture.entry();
        let desired = binding("antigravity", "a");
        let staged = integration::stage_binding(&fixture.dir, "ag", &previous, desired).unwrap();
        assert!(staged.proxy_environment.is_none());
        assert_eq!(
            staged.proxy_environment_recovery,
            vec![first.sealed_state.clone().unwrap()]
        );
        save_provider_binding(&fixture.dir, "ag", staged).unwrap();
        assert!(integration::has_owned_proxy(&fixture.dir, "ag").unwrap());
        let mut cleared = fixture.entry();
        integration::clear_owned(&fixture.dir, "ag", &mut cleared).unwrap();
        assert_eq!(cleared, original);
        let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
        settings["providerInstances"]["ag"] = Value::Object(cleared.clone());
        raw_settings(&fixture.dir, &settings);
        let mut unlinked = binding("antigravity", "a");
        unlinked.unlinked = true;
        save_provider_binding(&fixture.dir, "ag", unlinked).unwrap();
        assert!(!integration::has_owned_proxy(&fixture.dir, "ag").unwrap());
        manage("b");
        let rebound = integration::prepare(&fixture.dir, "ag", "b", &cleared)
            .await
            .unwrap();
        fixture.commit("b", &rebound);
        let mut actual = fixture.entry();
        integration::clear_owned(&fixture.dir, "ag", &mut actual).unwrap();
        assert_eq!(actual, original);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn bad_recovery_metadata_is_rejected_without_dropping_candidates() {
        let fixture = Fixture::new();
        manage("a");
        let mut bindings = load_persisted_bindings(&fixture.dir);
        bindings.get_mut("ag").unwrap().proxy_environment_recovery =
            vec!["unknown-one".into(), "unknown-two".into()];
        raw_bindings(&fixture.dir, &bindings);
        let before = std::fs::read(bindings_meta_path(&fixture.dir)).unwrap();
        assert!(
            integration::prepare(&fixture.dir, "ag", "a", &fixture.entry())
                .await
                .is_err()
        );
        assert_eq!(
            std::fs::read(bindings_meta_path(&fixture.dir)).unwrap(),
            before
        );
        assert!(events().iter().all(|event| !matches!(
            event,
            Event::Resolve(_) | Event::Metadata(_) | Event::Reload(_, _)
        )));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn offline_launch_quarantines_only_the_failed_antigravity_account() {
        let fixture = Fixture::new();
        manage("a");
        manage("b");
        access(|m| {
            m.listener_fail_routes.insert("mock-antigravity:b".into());
        });
        let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
        settings["providerInstances"]["bad"] = provider("antigravity");
        raw_settings(&fixture.dir, &settings);
        let mut bindings = load_persisted_bindings(&fixture.dir);
        bindings.insert("bad".into(), binding("antigravity", "b"));
        raw_bindings(&fixture.dir, &bindings);
        integration::before_launch("__default__", &fixture.dir)
            .await
            .unwrap();
        let after = read_t3_settings_json(&fixture.dir).unwrap();
        assert_eq!(after["providerInstances"]["bad"]["enabled"], json!(false));
        assert_eq!(after["providerInstances"]["ag"]["enabled"], json!(true));
        assert!(after["providerInstances"]["ag"]["environment"].is_array());
        for id in ["codex", "claude"] {
            assert_eq!(
                after["providerInstances"][id],
                settings["providerInstances"][id]
            );
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn quarantine_removes_failed_project_enables_and_preserves_every_other_field() {
        let fixture = Fixture::new();
        manage("a");
        access(|m| {
            m.listener_fail_routes.insert("mock-antigravity:a".into());
        });
        let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
        settings["providerInstances"]["healthy"] = provider("antigravity");
        settings["providerInstances"]["unbound"] = provider("antigravity");
        settings["providerInstances"]["unlinked"] = provider("antigravity");
        settings["projectSettingsOverrides"] = json!({
            "project-enable":{
                "providerInstances":{
                    "ag":{"enabled":true,"model":"ag-project-model","custom":{"keep":1}},
                    "healthy":{"enabled":true,"model":"healthy-project-model"},
                    "codex":{"enabled":true,"custom":{"keep":2}},
                    "claude":{"enabled":false,"model":"claude-project-model"},
                    "unbound":{"enabled":true,"custom":"keep-unbound"},
                    "unlinked":{"enabled":true,"custom":"keep-unlinked"},
                    "unknown":{"enabled":true,"custom":[1,2,3]}
                },
                "workingDirectory":"synthetic-project","custom":["keep"]
            },
            "project-disable":{
                "providerInstances":{"ag":{"enabled":false,"custom":"keep-false"},"healthy":{"enabled":false}},
                "custom":{"keep":true}
            },
            "project-no-flag":{"providerInstances":{"ag":{"model":"keep-without-enabled"}},"other":"keep"},
            "project-unrelated":{"other":{"keep":"all"}}
        });
        raw_settings(&fixture.dir, &settings);
        let mut bindings = load_persisted_bindings(&fixture.dir);
        bindings.insert("healthy".into(), binding("antigravity", "healthy-account"));
        let mut unlinked = binding("antigravity", "a");
        unlinked.unlinked = true;
        bindings.insert("unlinked".into(), unlinked);
        raw_bindings(&fixture.dir, &bindings);
        integration::before_launch("__default__", &fixture.dir)
            .await
            .unwrap();
        let mut expected = settings;
        expected["providerInstances"]["ag"]["enabled"] = json!(false);
        expected["projectSettingsOverrides"]["project-enable"]["providerInstances"]["ag"]
            .as_object_mut()
            .unwrap()
            .remove("enabled");
        assert_eq!(read_t3_settings_json(&fixture.dir).unwrap(), expected);
        assert_eq!(
            events()
                .iter()
                .filter(|event| matches!(event,Event::Offline(label) if label=="settings"))
                .count(),
            1
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn project_enable_is_persistently_removed_even_when_global_already_disabled() {
        let fixture = Fixture::new();
        manage("a");
        access(|m| m.listener_fails = true);
        let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
        settings["providerInstances"]["ag"]["enabled"] = json!(false);
        settings["projectSettingsOverrides"] = json!({
            "project-one":{"providerInstances":{"ag":{"enabled":true,"model":"retain-model"},"codex":{"enabled":true}},"custom":"one"},
            "project-two":{"providerInstances":{"ag":{"enabled":true,"custom":{"keep":"two"}},"claude":{"enabled":true}},"custom":"two"},
            "project-false":{"providerInstances":{"ag":{"enabled":false,"custom":"already-disabled"}}}
        });
        raw_settings(&fixture.dir, &settings);
        integration::before_launch("__default__", &fixture.dir)
            .await
            .unwrap();
        let mut expected = settings;
        for project in ["project-one", "project-two"] {
            expected["projectSettingsOverrides"][project]["providerInstances"]["ag"]
                .as_object_mut()
                .unwrap()
                .remove("enabled");
        }
        assert_eq!(read_t3_settings_json(&fixture.dir).unwrap(), expected);
        assert_eq!(
            events()
                .iter()
                .filter(|event| matches!(event,Event::Offline(label) if label=="settings"))
                .count(),
            1
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn missing_managed_builtin_or_lookup_error_is_quarantined_without_recreating_entry() {
        for lookup_error in [false, true] {
            let fixture = Fixture::new();
            if lookup_error {
                access(|m| m.resolver_fails = true);
            } else {
                manage("a");
            }
            let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
            settings["providerInstances"]
                .as_object_mut()
                .unwrap()
                .remove("ag");
            settings["providerInstances"]["healthy"] = provider("antigravity");
            settings["projectSettingsOverrides"] = json!({
                "project-true":{"providerInstances":{
                    "antigravity":{"enabled":true,"model":"retain-default-model","custom":{"keep":true}},
                    "healthy":{"enabled":true,"custom":"healthy"},
                    "codex":{"enabled":true,"custom":"codex"},
                    "claude":{"enabled":true,"custom":"claude"}
                },"other":{"keep":"project"}},
                "project-false":{"providerInstances":{"antigravity":{"enabled":false,"custom":"retain-false"}}},
                "project-no-flag":{"providerInstances":{"antigravity":{"model":"retain-without-flag"}}}
            });
            raw_settings(&fixture.dir, &settings);
            raw_bindings(
                &fixture.dir,
                &HashMap::from([("antigravity".into(), binding("antigravity", "a"))]),
            );
            let metadata = std::fs::read(bindings_meta_path(&fixture.dir)).unwrap();
            integration::before_launch("__default__", &fixture.dir)
                .await
                .unwrap();
            let mut expected = settings;
            expected["projectSettingsOverrides"]["project-true"]["providerInstances"]
                ["antigravity"]
                .as_object_mut()
                .unwrap()
                .remove("enabled");
            let actual = read_t3_settings_json(&fixture.dir).unwrap();
            assert_eq!(actual, expected);
            assert!(actual["providerInstances"].get("antigravity").is_none());
            assert_eq!(
                std::fs::read(bindings_meta_path(&fixture.dir)).unwrap(),
                metadata
            );
            assert!(events().iter().all(|event| !matches!(
                event,
                Event::Resolve(_)
                    | Event::Pairs
                    | Event::Seal
                    | Event::Metadata(_)
                    | Event::Reload(_, _)
            )));
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn missing_custom_and_unbound_or_unlinked_builtin_project_enables_are_not_owned() {
        for kind in ["custom", "unbound", "unlinked"] {
            let fixture = Fixture::new();
            manage("a");
            let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
            settings["providerInstances"]
                .as_object_mut()
                .unwrap()
                .remove("ag");
            let id = if kind == "custom" {
                "missing-custom"
            } else {
                "antigravity"
            };
            settings["projectSettingsOverrides"] = json!({"project":{"providerInstances":{
                "codex":{"enabled":true,"custom":"unchanged"}
            },"custom":"unchanged"}});
            settings["projectSettingsOverrides"]["project"]["providerInstances"][id] =
                json!({"enabled":true,"model":"retain-model"});
            raw_settings(&fixture.dir, &settings);
            let mut bindings = PersistedBindingsMap::new();
            if kind != "unbound" {
                let mut saved = binding("antigravity", "a");
                saved.unlinked = kind == "unlinked";
                bindings.insert(id.into(), saved);
            }
            raw_bindings(&fixture.dir, &bindings);
            integration::before_launch("__default__", &fixture.dir)
                .await
                .unwrap();
            assert_eq!(read_t3_settings_json(&fixture.dir).unwrap(), settings);
            assert!(events().iter().all(|event| !matches!(
                event,
                Event::Offline(_) | Event::Resolve(_) | Event::Metadata(_) | Event::Reload(_, _)
            )));
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn missing_owned_builtin_without_managed_proxy_keeps_legal_project_inheritance() {
        let fixture = Fixture::new();
        let mut settings = read_t3_settings_json(&fixture.dir).unwrap();
        settings["providerInstances"]
            .as_object_mut()
            .unwrap()
            .remove("ag");
        settings["projectSettingsOverrides"] = json!({"project":{"providerInstances":{
            "antigravity":{"enabled":true,"model":"inherit-ambient-network","custom":{"keep":1}},
            "codex":{"enabled":true}
        },"custom":"retain"}});
        raw_settings(&fixture.dir, &settings);
        raw_bindings(
            &fixture.dir,
            &HashMap::from([("antigravity".into(), binding("antigravity", "a"))]),
        );
        integration::before_launch("__default__", &fixture.dir)
            .await
            .unwrap();
        assert_eq!(read_t3_settings_json(&fixture.dir).unwrap(), settings);
        assert!(settings["providerInstances"].get("antigravity").is_none());
        assert!(events().iter().all(|event| !matches!(
            event,
            Event::Offline(_)
                | Event::Resolve(_)
                | Event::Pairs
                | Event::Metadata(_)
                | Event::Reload(_, _)
        )));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn sync_reaches_matching_accounts_in_custom_t3_instances() {
        let fixture = Fixture::new();
        manage("a");
        let custom = new_dir();
        raw_settings(
            &custom,
            &json!({"providerInstances":{"ag":provider("antigravity")}}),
        );
        raw_bindings(
            &custom,
            &HashMap::from([("ag".into(), binding("antigravity", "a"))]),
        );
        access(|m| {
            m.instances.push(t3code_instance::Instance {
                id: "custom".into(),
                user_data_dir: custom.to_string_lossy().into_owned(),
            })
        });
        integration::sync_account("a").await.unwrap();
        assert!(
            read_t3_settings_json(&custom).unwrap()["providerInstances"]["ag"]["environment"]
                .is_array()
        );
        assert!(
            read_t3_settings_json(&fixture.dir).unwrap()["providerInstances"]["ag"]["environment"]
                .is_array()
        );
    }
}
