fn native_remote_compaction_allowed(account: &CodexAccount, upstream: &str) -> bool {
    !codex_account::is_deepseek_account(account) && !codex_protocol::is_deepseek_model(upstream)
}

// Codex sends compaction_trigger to /responses. The capability applies to the
// whole provider, so every possible conversation upstream must support it.
fn profile_supports_remote_compaction(
    collection: &CodexLocalAccessCollection,
    api_key: &str,
    accounts: Option<&[CodexAccount]>,
) -> bool {
    if collection.gateway_mode != CodexLocalAccessGatewayMode::Native {
        return false;
    }
    let Some(key) = collection
        .api_keys
        .iter()
        .find(|key| key.enabled && !key.key.trim().is_empty() && key.key.trim() == api_key.trim())
    else {
        return false;
    };
    if key.provider_gateway.is_some()
        || key.model_routing.is_some()
        || key.workbuddy_delegate.is_some()
        || key.acp_desktop_catalog.is_some()
    {
        return false;
    }

    // Check configured membership, including paused accounts that may resume.
    // A missing account must not silently turn a mixed pool into an OAuth pool.
    let ids = effective_api_key_account_ids(collection, key);
    if ids.is_empty()
        || ids.iter().any(|id| {
            id.starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX)
                || id.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX)
        })
    {
        return false;
    }
    // Maintenance already has the catalog snapshot. During a transport-only
    // rewrite, avoid loading unrelated keys' accounts or image-only sources.
    let loaded: Vec<CodexAccount>;
    let accounts = match accounts {
        Some(accounts) => accounts,
        None => {
            loaded = codex_account::load_accounts_for_routing(&ids).collect();
            &loaded
        }
    };
    let compatible: HashSet<_> = accounts
        .iter()
        .filter(|account| {
            !account.is_api_key_auth()
                && !account.is_agent_identity_auth()
                && is_local_access_eligible_account(account)
        })
        .map(|account| account.id.as_str())
        .collect();
    ids.iter().all(|id| compatible.contains(id.as_str()))
}

fn profile_remote_compaction_needs_sync(provider: &toml_edit::Table, supported: bool) -> bool {
    let Some(item) = provider.get("capabilities") else {
        return supported;
    };
    let Some(capabilities) = item.as_table_like() else {
        return false;
    };
    match capabilities.get("remote_compaction") {
        None => supported,
        // Respect explicit opt-outs and unknown values from newer clients.
        Some(item) => !supported && item.as_str() == Some("v2"),
    }
}

fn reconcile_profile_remote_compaction(provider: &mut toml_edit::Table, supported: bool) -> bool {
    if !profile_remote_compaction_needs_sync(provider, supported) {
        return false;
    }
    if !provider.contains_key("capabilities") {
        provider["capabilities"] = toml_edit::table();
    }
    let Some(capabilities) = provider["capabilities"].as_table_like_mut() else {
        return false;
    };
    if supported {
        capabilities.insert("remote_compaction", value("v2"));
    } else {
        capabilities.remove("remote_compaction");
        if capabilities.is_empty() {
            provider.remove("capabilities");
        }
    }
    true
}

#[cfg(test)]
mod codex_remote_compaction_v2 {
    use super::*;

    fn pool() -> CodexLocalAccessCollection {
        let mut pool: CodexLocalAccessCollection = serde_json::from_value(json!({
            "enabled": true, "port": 1455, "apiKey": "fixture",
            "accountIds": ["official"], "createdAt": 1, "updatedAt": 1,
        }))
        .unwrap();
        normalize_collection_api_keys(&mut pool);
        pool
    }

    fn oauth() -> CodexAccount {
        CodexAccount::new(
            "official".into(),
            "fixture@example.invalid".into(),
            crate::models::codex::CodexTokens {
                id_token: "fixture".into(),
                access_token: "fixture".into(),
                refresh_token: None,
            },
        )
    }

    #[test]
    fn compaction_model_defaults_and_round_trips_without_changing_profile_support() {
        let mut pool = pool();
        assert_eq!(pool.compaction_model, None);
        pool.compaction_model = Some("gpt-6-luna".into());
        let saved = serde_json::to_value(&pool).unwrap();
        assert_eq!(saved["compactionModel"], "gpt-6-luna");
        let mut restored: CodexLocalAccessCollection = serde_json::from_value(saved).unwrap();
        assert!(profile_supports_remote_compaction(&restored, "fixture", Some(&[oauth()])));
        let mut deepseek = oauth();
        deepseek.id = "deepseek".into();
        deepseek.auth_mode = CodexAuthMode::Apikey;
        deepseek.api_base_url = Some("https://api.deepseek.com/v1".into());
        restored.account_ids.push(deepseek.id.clone());
        assert!(!profile_supports_remote_compaction(&restored, "fixture", Some(&[oauth(), deepseek.clone()])));
        assert!(native_remote_compaction_allowed(&oauth(), "gpt-6-luna"));
        assert!(!native_remote_compaction_allowed(&deepseek, "alias"));
        deepseek.api_base_url = Some("https://relay.invalid/v1".into());
        assert!(!native_remote_compaction_allowed(&deepseek, "relay/deepseek-v4-flash"));
        restored.compaction_model = None;
        assert!(serde_json::to_value(restored).unwrap().get("compactionModel").is_none());
    }

    #[test]
    fn compaction_model_patch_keeps_parallel_rule_edits_and_survives_stale_snapshots() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("service.json");
        let mut original = pool();
        original.compaction_model = Some("previous".into());
        save_collection_to_path(&path, &original).unwrap();
        let target = format!("relay/{} internal", "摘要".repeat(64));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                persist_model_rules_at_path(&path, None, None, Some(format!(" {target} "))).unwrap();
            });
            scope.spawn(|| {
                let alias = CodexLocalAccessModelAlias {
                    source_model: "gpt-6.1-terra".into(), alias: "summary".into(), fork: true,
                };
                persist_model_rules_at_path(&path, Some(vec![alias]), Some(vec!["secret".into()]), None)
                    .unwrap();
            });
        });
        let loaded = load_collection_from_path(&path).unwrap().unwrap();
        assert_eq!(loaded.compaction_model.as_deref(), Some(target.as_str()));
        assert_eq!(loaded.model_aliases[0].alias, "summary");
        assert_eq!(loaded.excluded_models, ["secret"]);
        let mut stale = loaded.clone();
        stale.compaction_model = original.compaction_model;
        save_collection_to_path(&path, &stale).unwrap();
        assert_eq!(load_collection_from_path(&path).unwrap().unwrap().compaction_model, Some(target));
        preserve_runtime_collection_fields(&mut stale, &loaded);
        assert_eq!(stale.compaction_model, loaded.compaction_model);

        let cleared = persist_model_rules_at_path(&path, None, None, Some("  ".into())).unwrap();
        assert_eq!(cleared.compaction_model, None);
        assert_eq!(cleared.model_aliases, loaded.model_aliases);
        assert_eq!(cleared.excluded_models, loaded.excluded_models);
        save_collection_to_path(&path, &loaded).unwrap();
        assert_eq!(load_collection_from_path(&path).unwrap().unwrap().compaction_model, None);
        let updated = persist_model_rules_at_path(&path, None, Some(vec![]), None).unwrap();
        assert!(updated.excluded_models.is_empty());
        assert_eq!(updated.model_aliases, loaded.model_aliases);
    }

    #[test]
    fn compaction_model_cannot_replace_a_missing_or_unreadable_service() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("service.json");
        let save = || persist_model_rules_at_path(&path, None, None, Some("summary".into()));
        assert!(save().is_err());
        assert!(!path.exists());
        fs::write(&path, "{broken").unwrap();
        assert!(save().is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "{broken");
    }

    #[test]
    fn follows_the_key_scope_and_fails_closed_for_missing_or_mixed_accounts() {
        let mut pool = pool();
        let mut third_party = oauth();
        third_party.id = "third-party".into();
        third_party.auth_mode = CodexAuthMode::Apikey;
        third_party.api_wire_api = Some("responses".into());
        let accounts = [oauth(), third_party];
        let mut web = oauth();
        web.token_source_mode = "chatgpt_web_session".into();
        assert!(!profile_supports_remote_compaction(
            &pool,
            &pool.api_key,
            Some(&[web])
        ));
        let supports = |pool: &CodexLocalAccessCollection| {
            profile_supports_remote_compaction(pool, &pool.api_key, Some(&accounts))
        };
        pool.image_generation_account_ids.push("third-party".into());
        assert!(supports(&pool));
        for prefix in [ANTIGRAVITY_ACP_SOURCE_PREFIX, WORKBUDDY_ACP_SOURCE_PREFIX] {
            pool.account_ids.push(format!("{prefix}fixture"));
            assert!(!supports(&pool));
            pool.account_ids.pop();
        }
        pool.account_ids.push("missing".into());
        assert!(!supports(&pool));
        pool.account_ids[1] = "third-party".into();
        assert!(!supports(&pool));
        pool.api_keys[0].inherit_account_pool = Some(false);
        pool.api_keys[0].account_ids = vec!["official".into()];
        assert!(supports(&pool));
        pool.api_keys[0].account_ids.clear();
        assert!(!supports(&pool));
    }

    #[test]
    fn rejects_unknown_keys_other_transports_and_provider_routes() {
        let mut pool = pool();
        let supports = |pool: &CodexLocalAccessCollection| {
            profile_supports_remote_compaction(pool, &pool.api_key, Some(&[oauth()]))
        };
        assert!(!profile_supports_remote_compaction(
            &pool,
            "unknown",
            Some(&[oauth()])
        ));
        pool.gateway_mode = CodexLocalAccessGatewayMode::Sidecar;
        assert!(!supports(&pool));
        pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
        pool.api_keys[0].enabled = false;
        assert!(!supports(&pool));
        pool.api_keys[0].enabled = true;
        pool.api_keys[0].model_routing = Some(CodexLocalAccessModelRouting {
            default_route: "oauth".into(),
            failure_policy: "strict".into(),
            routes: vec![],
        });
        assert!(!supports(&pool));
        pool.api_keys[0].model_routing = None;
        pool.api_keys[0].provider_gateway = Some(
            serde_json::from_value(json!({
                "baseUrl": "https://example.invalid", "apiKey": "fixture", "upstreamModel": "model",
            }))
            .unwrap(),
        );
        assert!(!supports(&pool));
    }

    #[test]
    fn transport_rewrite_clears_stale_v2_when_the_pool_becomes_empty() {
        let dir = tempfile::tempdir().unwrap();
        let mut pool = pool();
        pool.account_ids.clear();
        let path = profile_config_path(dir.path());
        let id = CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID;
        let config = format!(
            "model_provider = '{id}'\n[model_providers.{id}.capabilities]\nremote_compaction = 'v2'\nexternal_web_access = false\n"
        );
        fs::write(&path, config).unwrap();
        write_local_access_profile_transport_config(dir.path(), &pool, &pool.api_key, None, true)
            .unwrap();
        let doc: Document = fs::read_to_string(path).unwrap().parse().unwrap();
        let capabilities = &doc["model_providers"][id]["capabilities"];
        assert!(capabilities.get("remote_compaction").is_none());
        assert_eq!(capabilities["external_web_access"].as_bool(), Some(false));
    }

    #[test]
    fn reconciles_managed_capability_without_changing_sibling_keys_or_opt_outs() {
        for initial in [
            "capabilities = { external_web_access = false }",
            "[capabilities]\nexternal_web_access = false",
            "capabilities.external_web_access = false",
        ] {
            let mut doc: Document = initial.parse().unwrap();
            assert!(reconcile_profile_remote_compaction(
                doc.as_table_mut(),
                true
            ));
            let mut doc: Document = doc.to_string().parse().unwrap();
            assert_eq!(
                doc["capabilities"]["remote_compaction"].as_str(),
                Some("v2")
            );
            assert!(!reconcile_profile_remote_compaction(
                doc.as_table_mut(),
                true
            ));
            assert!(reconcile_profile_remote_compaction(
                doc.as_table_mut(),
                false
            ));
            assert!(doc["capabilities"].get("remote_compaction").is_none());
            assert_eq!(
                doc["capabilities"]["external_web_access"].as_bool(),
                Some(false)
            );
        }
        let mut provider = toml_edit::Table::new();
        assert!(reconcile_profile_remote_compaction(&mut provider, true));
        assert!(reconcile_profile_remote_compaction(&mut provider, false));
        assert!(provider.is_empty());
        let mut doc: Document = "capabilities.remote_compaction = 'unsupported'"
            .parse()
            .unwrap();
        assert!(!reconcile_profile_remote_compaction(
            doc.as_table_mut(),
            true
        ));
        assert_eq!(
            doc["capabilities"]["remote_compaction"].as_str(),
            Some("unsupported")
        );
    }
}
