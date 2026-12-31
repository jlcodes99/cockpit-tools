// Background removal is deliberately narrower than a user saving the whole
// service. Never enumerate, sanitize, reauthorize, recycle or delete logins.
// Preserve unknown fields, other keys' grants and unrelated routing settings.
fn remove_fingerprint_member_at(
    path: &Path,
    id: &str,
    still_same_login: impl FnOnce() -> bool,
) -> Result<Option<CodexLocalAccessCollection>, String> {
    use crate::modules::atomic_write::update_existing_string_atomic;
    if id.is_empty() || id.trim() != id {
        return Err("PELICAN_INVALID_MEMBER".into());
    }
    let mut published = None;
    update_existing_string_atomic(path, usize::MAX, |raw| {
        let mut doc: Value = serde_json::from_str(raw).map_err(|_| "PELICAN_POOL_INVALID")?;
        // Refuse a malformed snapshot before changing even a single field.
        let original: CodexLocalAccessCollection =
            serde_json::from_value(doc.clone()).map_err(|_| "PELICAN_POOL_INVALID")?;
        let contains = |ids: &[String]| ids.iter().any(|value| value == id);
        if !contains(&original.account_ids)
            && !contains(&original.image_generation_account_ids)
            && !original
                .account_pools
                .iter()
                .any(|pool| contains(&pool.account_ids))
            && !original
                .api_keys
                .iter()
                .any(|key| contains(&key.account_ids))
        {
            return Ok(None);
        }
        if !still_same_login() {
            return Err("PELICAN_ACCOUNT_CHANGED".into());
        }
        let exclude = |object: &mut Value, field: &str| {
            let Some(values) = object.get_mut(field).and_then(Value::as_array_mut) else {
                return false;
            };
            let before = values.len();
            values.retain(|value| value.as_str() != Some(id));
            before != values.len()
        };
        let remove_rules = |object: &mut Value, field: &str| {
            if let Some(values) = object.get_mut(field).and_then(Value::as_array_mut) {
                values.retain(|rule| rule["accountId"].as_str() != Some(id));
            }
        };
        for field in [
            "accountIds",
            "pausedAccountIds",
            "imageGenerationAccountIds",
        ] {
            exclude(&mut doc, field);
        }
        if let Some(pools) = doc.get_mut("accountPools").and_then(Value::as_array_mut) {
            for pool in pools {
                exclude(pool, "accountIds");
            }
        }
        if let Some(keys) = doc.get_mut("apiKeys").and_then(Value::as_array_mut) {
            for key in keys {
                if exclude(key, "accountIds") && key["inheritAccountPool"].is_null() {
                    // For legacy keys an empty list implicitly means "all".
                    key["inheritAccountPool"] = Value::Bool(false);
                }
                exclude(key, "priorityAccountIds");
                if key["preferredAccountId"].as_str() == Some(id) {
                    key.as_object_mut().unwrap().remove("preferredAccountId");
                }
            }
        }
        for field in [
            "officialAccountBindings",
            "serviceAccountIdentityFingerprints",
            "imageGenerationAccountModels",
            "imageGenerationAccountPolicies",
        ] {
            if let Some(map) = doc.get_mut(field).and_then(Value::as_object_mut) {
                map.remove(id);
            }
        }
        if original.bound_oauth_account_id.as_deref() == Some(id) {
            let object = doc.as_object_mut().ok_or("PELICAN_POOL_INVALID")?;
            object.remove("boundOauthAccountId");
            object.remove("boundOauthQuotaReserve");
        }
        remove_rules(&mut doc, "customRoutingRules");
        remove_rules(&mut doc, "accountModelRules");
        if let Some(fallback) = doc.get_mut("capabilityFallback") {
            exclude(fallback, "accountIds");
            remove_rules(fallback, "overrides");
        }
        if let Some(multi) = doc.get_mut("multiAgent") {
            remove_rules(multi, "compatModels");
        }
        doc["accountPoolRevision"] = original
            .account_pool_revision
            .checked_add(1)
            .ok_or("ACCOUNT_POOL_REVISION_EXHAUSTED")?
            .into();
        doc["chatgptPlanServiceRevision"] = original
            .chatgpt_plan_service_revision
            .checked_add(1)
            .ok_or("CHATGPT_PLAN_SERVICE_CHANGED")?
            .into();
        doc["updatedAt"] = now_ms().max(original.updated_at).into();
        let mut next: CodexLocalAccessCollection =
            serde_json::from_value(doc.clone()).map_err(|_| "PELICAN_POOL_INVALID")?;
        apply_named_account_pool_scopes(&mut next);
        if contains(&effective_sidecar_account_ids(&next)) {
            // An unsupported special route must not be silently redirected.
            return Err("PELICAN_POOL_UNSUPPORTED_ROUTE".into());
        }
        published = Some(next);
        serde_json::to_string_pretty(&doc)
            .map(Some)
            .map_err(|e| e.to_string())
    })?;
    Ok(published)
}

pub(crate) async fn remove_fingerprint_member(id: &str, expected: &str) -> Result<bool, String> {
    // Match manual pool edits: they can start a cold load while holding this lock.
    let _guard = image_configuration_update_lock().lock().await;
    let load_guard = reserve_cold_runtime_load().await;
    let (id, expected) = (id.to_owned(), expected.to_owned());
    let (changed, bridge) = tokio::task::spawn_blocking(move || {
        let _load_guard = load_guard;
        let path = local_access_file_path()?;
        let mut runtime = gateway_runtime().blocking_lock();
        let next = remove_fingerprint_member_at(&path, &id, || {
            crate::modules::codex_pelican::monitor::current_identity(&id).as_ref()
                == Some(&expected)
        })?;
        let Some(collection) = next else {
            return Ok::<_, String>((false, None));
        };
        if runtime.loaded {
            sync_runtime_collection(&mut runtime, collection);
        }
        let bridge = runtime
            .native_health_source
            .as_ref()
            .and_then(|host| host.upgrade());
        Ok((true, bridge.map(|host| (host, id))))
    })
    .await
    .map_err(|_| "PELICAN_POOL_WORKER")??;
    drop(_guard);
    if changed {
        emit_local_access_state_updated();
        if let Some((host, id)) = bridge {
            let _ = reset_native_scheduler_accounts(&host, &HashSet::from([id])).await;
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod fingerprint_pool_tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn fingerprint_edit_serializes_with_cold_load_without_starting_the_service() {
        let Some(_root) = isolated_owner_test_dir(concat!(
            module_path!(),
            "::fingerprint_edit_serializes_with_cold_load_without_starting_the_service"
        )) else {
            return;
        };
        let manual = image_configuration_update_lock().lock().await;
        let mut edit = Box::pin(remove_fingerprint_member("absent", "unused"));
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(30), &mut edit)
                .await
                .is_err()
        );
        let loader = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            reserve_cold_runtime_load(),
        )
        .await
        .unwrap()
        .unwrap();
        drop(manual);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(30), &mut edit)
                .await
                .is_err()
        );
        drop(loader);
        assert!(
            !tokio::time::timeout(std::time::Duration::from_secs(5), edit)
                .await
                .unwrap()
                .unwrap()
        );
        assert!(!gateway_runtime().lock().await.loaded);
        assert!(!local_access_file_path().unwrap().exists());
        assert!(!GATEWAY_RUNTIME_LOAD_IN_FLIGHT.load(Ordering::SeqCst));
    }

    fn fixture() -> Value {
        json!({
            "enabled":true,"apiKey":"local-key","port":12500,"createdAt":1,"updatedAt":2,
            "accountIds":["a","a-other","b"],"pausedAccountIds":["a","b"],
            "accountPools":[
                {"id":"shared","label":"Shared","accountIds":["a","b"]},
                {"id":"last","label":"One","accountIds":["a"]}
            ],
            "apiKeys":[
                {"id":"inherit","key":"k1","label":"All","inheritAccountPool":true},
                {"id":"solo","key":"k2","label":"Legacy","accountIds":["a"],"priorityAccountIds":["a"]},
                {"id":"named","key":"k3","label":"Shared","accountPoolId":"shared","inheritAccountPool":false,
                    "accountIds":["a","b"],"priorityAccountIds":["b","a"],"preferredAccountId":"a"},
                {"id":"blank","key":"k4","label":"Empty","accountPoolId":"last","inheritAccountPool":false,"accountIds":["a"]},
                {"id":"other","key":"k5","label":"Other","accountIds":["a-other"],"extra":{"preserve":true},"tokenUsed":14}
            ],
            "customRoutingRules":[{"accountId":"a"},{"accountId":"b"}],
            "accountModelRules":[{"accountId":"a"},{"accountId":"a-other"}],
            "imageGenerationAccountIds":["a-other","a"],
            "imageGenerationAccountModels":{"a":"image","a-other":"image"},
            "officialAccountBindings":{"a":"registration-a","a-other":"registration-other"},
            "serviceAccountIdentityFingerprints":{"a":"fp-a","b":"fp-b"},
            "boundOauthAccountId":"a", "capabilityFallback":{"accountIds":["a","b"]},
            "accountPoolRevision":3,"chatgptPlanServiceRevision":7,
            "unrelated":{"accountIds":["a","b"],"confidential":"keep"}
        })
    }

    #[tokio::test]
    async fn active_gateway_and_reloaded_keys_keep_only_their_original_remaining_members() {
        let Some(root) = isolated_owner_test_dir(concat!(
            module_path!(),
            "::active_gateway_and_reloaded_keys_keep_only_their_original_remaining_members"
        )) else {
            return;
        };
        assert!(root.starts_with(std::env::temp_dir()));
        let account = CodexAccount::new(
            "a".into(),
            "test@example.invalid".into(),
            crate::models::codex::CodexTokens {
                access_token: "fixture".into(),
                refresh_token: None,
                id_token: "fixture".into(),
            },
        );
        codex_account::save_account(&account).unwrap();
        let expected = crate::modules::codex_pelican::monitor::current_identity("a").unwrap();
        let path = local_access_file_path().unwrap();
        let original = fixture().to_string();
        std::fs::write(&path, &original).unwrap();
        let mut before: CodexLocalAccessCollection = serde_json::from_str(&original).unwrap();
        normalize_collection_api_keys(&mut before);
        {
            let mut runtime = gateway_runtime().lock().await;
            runtime.loaded = true;
            runtime.collection = Some(before.clone());
        }
        assert!(remove_fingerprint_member("a", "wrong-login").await.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        assert!(remove_fingerprint_member("a", &expected).await.unwrap());
        let live = gateway_runtime().lock().await.collection.clone().unwrap();
        let mut reloaded: CodexLocalAccessCollection =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        normalize_collection_api_keys(&mut reloaded);
        for next in [&live, &reloaded] {
            assert_eq!(next.api_keys.len(), before.api_keys.len());
            assert_eq!(next.account_ids, ["a-other", "b"]);
            assert_eq!(next.paused_account_ids, ["b"]);
            assert!(!effective_sidecar_account_ids(next)
                .iter()
                .any(|id| id == "a"));
            for (prev, key) in before.api_keys.iter().zip(&next.api_keys) {
                assert_eq!((&key.id, &key.key), (&prev.id, &prev.key));
                let mut allowed = native_scoped_account_ids(&before, Some(prev));
                allowed.retain(|id| id != "a");
                assert_eq!(native_scoped_account_ids(next, Some(key)), allowed);
            }
        }
    }

    #[test]
    fn exact_member_removed_from_all_scopes_without_touching_login_records_or_other_keys() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("api.json");
        let original = fixture();
        std::fs::write(&path, original.to_string()).unwrap();
        let files = [
            (
                "a.json",
                r#"{"id":"a","email":"shared@example.invalid","tokens":{"refresh_token":"fixture-a"}}"#,
            ),
            (
                "a-other.json",
                r#"{"id":"a-other","email":"shared@example.invalid","tokens":{"refresh_token":"fixture-other"}}"#,
            ),
            (
                "accounts.json",
                r#"{"current_account_id":"a","accounts":["a","a-other","b"]}"#,
            ),
        ];
        for (file, contents) in files {
            std::fs::write(root.path().join(file), contents).unwrap();
        }
        let next = remove_fingerprint_member_at(&path, "a", || true)
            .unwrap()
            .unwrap();
        assert_eq!(next.account_ids, ["a-other", "b"]);
        assert_eq!(next.paused_account_ids, ["b"]);
        assert_eq!(next.account_pools[0].account_ids, ["b"]);
        assert!(next.account_pools[1].account_ids.is_empty());
        assert!(next.bound_oauth_account_id.is_none());
        assert_eq!(next.api_keys[2].priority_account_ids, ["b"]);
        assert_eq!(next.api_keys[1].inherit_account_pool, Some(false));
        assert!(native_scoped_account_ids(&next, Some(&next.api_keys[1])).is_empty());
        assert!(native_scoped_account_ids(&next, Some(&next.api_keys[3])).is_empty());
        assert_eq!(
            native_scoped_account_ids(&next, Some(&next.api_keys[0])),
            ["a-other"]
        );
        assert_eq!(next.image_generation_account_ids, ["a-other"]);
        assert_eq!(next.capability_fallback.account_ids, ["b"]);
        assert_eq!(next.custom_routing_rules.len(), 1);
        assert_eq!(next.account_model_rules.len(), 1);
        assert!(!effective_sidecar_account_ids(&next).contains(&"a".to_owned()));
        assert_eq!(
            (
                next.account_pool_revision,
                next.chatgpt_plan_service_revision
            ),
            (4, 8)
        );
        let saved = std::fs::read(&path).unwrap();
        let raw: Value = serde_json::from_slice(&saved).unwrap();
        assert_eq!(raw["apiKeys"][4], original["apiKeys"][4]);
        assert_eq!(raw["unrelated"], original["unrelated"]);
        assert_eq!(
            raw["officialAccountBindings"],
            json!({"a-other":"registration-other"})
        );
        assert_eq!(
            raw["serviceAccountIdentityFingerprints"],
            json!({"b":"fp-b"})
        );
        assert_eq!(raw["apiKeys"][1]["inheritAccountPool"], false);
        assert_eq!(raw["apiKeys"][3]["accountIds"], json!([]));
        assert!(
            remove_fingerprint_member_at(&path, "a", || panic!("already absent"))
                .unwrap()
                .is_none()
        );
        assert_eq!(std::fs::read(&path).unwrap(), saved);
        for (file, contents) in files {
            assert_eq!(
                std::fs::read_to_string(root.path().join(file)).unwrap(),
                contents
            );
        }
    }

    #[test]
    fn absent_replaced_invalid_or_unreadable_accounts_never_rewrite_the_pool() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("api.json");
        assert!(remove_fingerprint_member_at(&path, "a", || true)
            .unwrap()
            .is_none());
        assert!(!path.exists());
        let original = fixture().to_string();
        std::fs::write(&path, &original).unwrap();
        assert!(remove_fingerprint_member_at(&path, "not-a", || true)
            .unwrap()
            .is_none());
        assert!(remove_fingerprint_member_at(&path, "a", || false).is_err());
        assert!(remove_fingerprint_member_at(&path, " a ", || true).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        for corrupt in ["{", "{}", r#"{"accountIds":["a"]}"#] {
            std::fs::write(&path, corrupt).unwrap();
            assert!(remove_fingerprint_member_at(&path, "a", || true).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), corrupt);
        }
    }

    #[test]
    fn isolated_key_and_named_pool_only_members_are_removed_without_widening_scope() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("api.json");
        for (key, pool) in [(true, false), (false, true), (true, true)] {
            let mut original = fixture();
            original["accountIds"] = json!(["b"]);
            original["imageGenerationAccountIds"] = json!([]);
            if !key {
                original["apiKeys"] = json!([]);
            }
            if !pool {
                original["accountPools"] = json!([]);
            }
            std::fs::write(&path, original.to_string()).unwrap();
            let next = remove_fingerprint_member_at(&path, "a", || true)
                .unwrap()
                .unwrap();
            assert_eq!(next.account_ids, ["b"]);
            assert!(next
                .account_pools
                .iter()
                .all(|pool| !pool.account_ids.contains(&"a".to_string())));
            assert!(next
                .api_keys
                .iter()
                .all(|key| !key.account_ids.contains(&"a".to_string())));
        }
    }
}
