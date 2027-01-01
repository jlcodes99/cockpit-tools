// The ACP scheduler is local to this gateway. Reading status or updating its
// limits must not start a listener, restart the gateway or reopen a CLI.
use crate::models::codex_local_access::{CodexAcpLimits, CodexAcpStatus};

fn acp_status_snapshot(runtime: &GatewayRuntime, release_idle: bool) -> CodexAcpStatus {
    if let Some(handle) = runtime
        .native_handle
        .as_ref()
        .filter(|handle| runtime.running && !handle.is_finished())
    {
        return handle.acp_status(release_idle);
    }
    CodexAcpStatus {
        limits: runtime
            .collection
            .as_ref()
            .map(|c| c.acp_limits)
            .unwrap_or_default(),
        ..Default::default()
    }
}

pub async fn local_access_acp_status(release_idle: bool) -> Result<CodexAcpStatus, String> {
    ensure_runtime_loaded_without_start_with_profile_restore(false).await?;
    let runtime = gateway_runtime().lock().await;
    Ok(acp_status_snapshot(&runtime, release_idle))
}

fn persist_acp_limits(path: &Path, limits: CodexAcpLimits) -> Result<i64, String> {
    if !limits.is_valid() {
        return Err("CODEX_LOCAL_ACCESS_INVALID_ACP_LIMITS".into());
    }
    let mut updated_at = 0;
    update_string_atomic(path, |current| {
        // Modify only our fields in the latest document, including when a
        // different writer just changed its account list or usage counters.
        let mut document: Value = serde_json::from_str(current.ok_or("ACP_LIMITS_STORAGE")?)
            .map_err(|_| "ACP_LIMITS_STORAGE")?;
        let previous = document["updatedAt"].as_i64().ok_or("ACP_LIMITS_STORAGE")?;
        updated_at = previous.max(now_ms());
        document["acpLimits"] = json!(limits);
        document["updatedAt"] = json!(updated_at);
        serde_json::to_string_pretty(&document).map_err(|_| "ACP_LIMITS_STORAGE".to_string())
    })?;
    Ok(updated_at)
}

pub async fn update_local_access_acp_limits(
    limits: CodexAcpLimits,
) -> Result<CodexAcpStatus, String> {
    ensure_runtime_loaded_without_start_with_profile_restore(false).await?;
    tokio::task::spawn_blocking(move || {
        // Serialize persistence and publication together, even if the caller
        // disconnects after the write. No runtime lock is held during I/O.
        static SAVES: TokioMutex<()> = TokioMutex::const_new(());
        let guard = SAVES.blocking_lock();
        let updated_at = persist_acp_limits(&local_access_file_path()?, limits)?;
        let status = {
            let mut runtime = gateway_runtime().blocking_lock();
            let collection = runtime.collection.as_mut().ok_or("ACP_LIMITS_STORAGE")?;
            collection.acp_limits = limits;
            collection.updated_at = collection.updated_at.max(updated_at);
            if let (Some(handle), Some(current)) = (&runtime.native_handle, &runtime.collection) {
                handle.set_acp_limits(current);
            }
            acp_status_snapshot(&runtime, false)
        };
        drop(guard);
        emit_local_access_state_updated();
        Ok(status)
    })
    .await
    .map_err(|_| "ACP_LIMITS_STORAGE".to_string())?
}

#[cfg(test)]
mod acp_limits_tests {
    use super::*;

    fn fixture() -> Value {
        json!({
            "enabled": false, "port": 1455, "apiKey": "fixture",
            "accountIds": ["member"], "accountConcurrencyWaitMs": 19000,
            "createdAt": 1, "updatedAt": 2
        })
    }

    fn custom_limits() -> CodexAcpLimits {
        CodexAcpLimits {
            max_resident: 16,
            max_concurrent: 12,
            workbuddy_max_concurrent: 10,
            antigravity_max_concurrent: 0,
            workbuddy_idle_minutes: 0,
            antigravity_idle_minutes: 5,
        }
    }

    #[test]
    fn old_and_invalid_optional_settings_keep_the_pool_usable() {
        for stored in [
            None,
            Some(json!(null)),
            Some(json!("invalid")),
            Some(json!({"maxResident": 0})),
        ] {
            let mut doc = fixture();
            if let Some(stored) = stored {
                doc["acpLimits"] = stored;
            }
            let collection = serde_json::from_value::<CodexLocalAccessCollection>(doc).unwrap();
            assert_eq!(collection.acp_limits, CodexAcpLimits::default());
            assert_eq!(collection.account_ids, ["member"]);
        }
        let mut doc = fixture();
        doc["acpLimits"] = json!(custom_limits());
        doc["acpLimits"]["maxResident"] = json!(1);
        let collection = serde_json::from_value::<CodexLocalAccessCollection>(doc).unwrap();
        assert_eq!(collection.acp_limits, CodexAcpLimits::default());
    }

    #[test]
    fn limits_survive_reload_and_stale_writers_while_stopped() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("collection.json");
        let mut doc = fixture();
        doc["otherSetting"] = json!(42);
        let mut stale: CodexLocalAccessCollection = serde_json::from_value(doc.clone()).unwrap();
        std::fs::write(&path, doc.to_string()).unwrap();
        let limits = custom_limits();
        let updated = persist_acp_limits(&path, limits).unwrap();
        let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["otherSetting"], 42);
        assert_eq!(saved["acpLimits"]["workbuddyMaxConcurrent"], 10);
        assert_eq!(saved["acpLimits"]["antigravityIdleMinutes"], 5);
        assert_eq!(saved["updatedAt"], updated);

        let current = load_collection_from_path(&path).unwrap().unwrap();
        assert_eq!(current.acp_limits, limits);
        stale.max_account_concurrency = 3;
        save_collection_to_path(&path, &stale).unwrap();
        preserve_runtime_collection_fields(&mut stale, &current);
        let reloaded = load_collection_from_path(&path).unwrap().unwrap();
        assert_eq!(reloaded.acp_limits, limits);
        assert_eq!(stale.acp_limits, limits);
        assert_eq!(reloaded.max_account_concurrency, 3);
        assert_eq!(reloaded.account_concurrency_wait_ms, 19000);
        assert_eq!(reloaded.account_ids, ["member"]);
        assert!(!reloaded.enabled);

        let runtime = GatewayRuntime {
            collection: Some(reloaded),
            ..Default::default()
        };
        let status = acp_status_snapshot(&runtime, true);
        assert_eq!(status.limits, limits);
        assert!(!status.running);
        assert_eq!(status.released, 0);
    }

    #[test]
    fn unrelated_changes_do_not_erase_an_unreadable_limits_section() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("collection.json");
        let mut doc = fixture();
        doc["acpLimits"] = json!({"maxResident": "broken", "maxConcurrent": 2});
        std::fs::write(&path, doc.to_string()).unwrap();
        let mut pool = load_collection_from_path(&path).unwrap().unwrap();
        pool.max_account_concurrency = 3;
        save_collection_to_path(&path, &pool).unwrap();
        let stored: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(stored["acpLimits"], doc["acpLimits"]);
        assert_eq!(stored["maxAccountConcurrency"], 3);
        persist_acp_limits(&path, custom_limits()).unwrap();
        assert_eq!(
            load_collection_from_path(&path)
                .unwrap()
                .unwrap()
                .acp_limits,
            custom_limits()
        );
    }

    #[test]
    fn invalid_limits_do_not_replace_saved_settings() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("collection.json");
        let original = fixture().to_string();
        std::fs::write(&path, &original).unwrap();
        let valid = custom_limits();
        for invalid in [
            CodexAcpLimits {
                max_resident: 65,
                ..valid
            },
            CodexAcpLimits {
                max_concurrent: 0,
                ..valid
            },
            CodexAcpLimits {
                max_concurrent: 17,
                ..valid
            },
            CodexAcpLimits {
                workbuddy_max_concurrent: 65,
                ..valid
            },
            CodexAcpLimits {
                antigravity_max_concurrent: 65,
                ..valid
            },
            CodexAcpLimits {
                workbuddy_idle_minutes: 61,
                ..valid
            },
            CodexAcpLimits {
                antigravity_idle_minutes: 61,
                ..valid
            },
        ] {
            assert!(persist_acp_limits(&path, invalid).is_err());
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        std::fs::write(&path, "{").unwrap();
        assert!(persist_acp_limits(&path, valid).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{");
    }
}
