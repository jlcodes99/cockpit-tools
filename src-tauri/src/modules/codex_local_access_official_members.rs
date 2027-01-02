// Preserve existing membership during partial reads. This does not supply
// credentials or allow a new member or a change of authorization.
fn retain_unreadable_service_member(
    unchanged: bool,
    status: impl FnOnce() -> Result<codex_account::CodexAccountStorageStatus, String>,
) -> bool {
    unchanged && !matches!(status(), Ok(codex_account::CodexAccountStorageStatus::Deleted))
}

#[cfg(test)]
#[test]
fn partial_account_read_only_preserves_existing_non_deleted_members() {
    use codex_account::CodexAccountStorageStatus::*;
    assert!(retain_unreadable_service_member(true, || Ok(Missing)));
    assert!(retain_unreadable_service_member(true, || Ok(Present)));
    assert!(retain_unreadable_service_member(true, || Err("busy".into())));
    assert!(!retain_unreadable_service_member(true, || Ok(Deleted)));
    assert!(!retain_unreadable_service_member(false, || panic!("new or rebound")));
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberSaveResult {
    #[serde(flatten)]
    state: CodexLocalAccessState,
    skipped_accounts: Vec<CodexLocalAccessAppendAccountSkipped>,
}

#[derive(Default)]
struct AcpMemberCatalogs {
    antigravity: HashMap<String, Vec<AcpPoolModel>>,
    workbuddy: HashMap<String, Vec<AcpPoolModel>>,
    skipped: Vec<CodexLocalAccessAppendAccountSkipped>,
}

async fn probe_acp_pool_member(id: String) -> Result<Vec<AcpPoolModel>, String> {
    if let Some(source) = id.strip_prefix(WORKBUDDY_ACP_SOURCE_PREFIX) {
        probe_workbuddy_acp_models(source).await
    } else {
        probe_antigravity_pool_member(&id).await
    }
}

// Metadata discovery starts a CLI. Share the runtime's two metadata slots
// across platforms and finish discovery before taking the pool write lock.
async fn prepare_acp_pool_members<F, Fut>(
    collection: Option<&CodexLocalAccessCollection>,
    ids: &[String],
    probe: F,
) -> Result<AcpMemberCatalogs, String>
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<AcpPoolModel>, String>>,
{
    let mut pending = Vec::new();
    let mut seen = HashSet::new();
    for id in ids {
        let workbuddy = id.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX);
        if !(workbuddy || id.starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX)) || !seen.insert(id) {
            continue;
        }
        if let Some(current) = collection {
            if current.workbuddy_account_models.contains_key(id)
                || current.antigravity_account_models.contains_key(id)
            {
                continue;
            }
            if current.gateway_mode != CodexLocalAccessGatewayMode::Native {
                return Err(if workbuddy { "WORKBUDDY_DELEGATE_NATIVE_SERVICE_REQUIRED" }
                    else { "ANTIGRAVITY_ACP_NATIVE_REQUIRED" }.into());
            }
        }
        pending.push(id.clone());
    }
    let mut probes = stream::iter(pending).map(|id| {
        let result = probe(id.clone());
        async move { (id, result.await) }
    }).buffer_unordered(2);
    let mut catalogs = AcpMemberCatalogs::default();
    while let Some((id, result)) = probes.next().await {
        match result {
            Ok(models) if id.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX) => {
                catalogs.workbuddy.insert(id, models);
            }
            Ok(models) => {
                catalogs.antigravity.insert(id, models);
            }
            Err(reason) => {
                logger::log_warn(&format!("[Codex API] member catalog unavailable: {id}, {reason}"));
                catalogs.skipped.push(CodexLocalAccessAppendAccountSkipped { account_id: id, reason });
            }
        }
    }
    Ok(catalogs)
}

// The member is always the original account. Independent authorization is a
// selected credential, never an account replacement in business configuration.
pub async fn save_local_access_accounts_with_official_bindings(
    account_ids: Vec<String>,
    backup_account_ids: Option<Vec<String>>,
    preferred_account_ids: Option<Vec<String>>,
    session_affinity: Option<bool>,
    session_affinity_ttl_ms: Option<i64>,
    image_generation_account_policies: Option<
        HashMap<String, CodexLocalAccessImageGenerationPolicy>,
    >,
    official_account_bindings: Option<HashMap<String, String>>,
    chat_client_tool_search: Option<bool>,
    chat_skip_old_reasoning: Option<bool>,
    session_identity_mapping_enabled: Option<bool>,
    switch_notice_mode: Option<crate::models::codex_local_access::SwitchNoticeMode>,
) -> Result<MemberSaveResult, String> {
    ensure_runtime_loaded_without_start().await?;
    let original = gateway_runtime()
        .lock()
        .await
        .collection
        .clone()
        .map(Ok)
        .unwrap_or_else(new_local_access_collection)?;
    let mut account_ids = normalize_account_id_list(account_ids);
    if account_ids.iter().any(|id| {
        id.starts_with(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)
            && !(original.account_ids.contains(id) && service_account_paused(&original, id))
    }) {
        return Err("CHATGPT_PLAN_BINDING_REQUIRED".into());
    }
    if official_account_bindings
        .as_ref()
        .is_some_and(|bindings| bindings.keys().any(|id| !account_ids.contains(id)))
    {
        return Err("CHATGPT_PLAN_SOURCE_INVALID".into());
    }
    let mut bindings =
        official_account_bindings.unwrap_or_else(|| original.official_account_bindings.clone());
    bindings.retain(|id, _| account_ids.contains(id));
    if !bindings.is_empty() && original.gateway_mode != CodexLocalAccessGatewayMode::Native {
        return Err("CHATGPT_PLAN_NATIVE_REQUIRED".into());
    }
    let AcpMemberCatalogs {
        antigravity: antigravity_members, workbuddy: workbuddy_members, skipped,
    } = prepare_acp_pool_members(Some(&original), &account_ids, probe_acp_pool_member).await?;
    let failed: HashSet<_> = skipped.iter().map(|item| item.account_id.clone()).collect();
    account_ids.retain(|id| !failed.contains(id) || original.account_ids.contains(id));
    // A failed replacement must not silently turn into clearing the entire pool.
    if account_ids.is_empty() && !skipped.is_empty() {
        return Ok(MemberSaveResult {
            state: snapshot_state_without_gateway_reload().await?, skipped_accounts: skipped,
        });
    }
    bindings.retain(|id, _| account_ids.contains(id));
    let mut snapshots = HashMap::new();
    for (source, registration) in &bindings {
        if original.account_ids.contains(source)
            && original.official_account_bindings.get(source) == Some(registration)
        {
            continue;
        }
        crate::modules::chatgpt_plan::access_token(registration, false).await?;
        snapshots.insert(
            source.clone(),
            crate::modules::chatgpt_plan::validate_source_binding_snapshot(registration, source)
                .await?,
        );
    }
    let removed = original
        .account_ids
        .iter()
        .filter(|id| !account_ids.contains(id))
        .cloned()
        .collect::<Vec<_>>();
    crate::modules::chatgpt_plan_service::remember_modes_before_removal(
        &original.account_ids,
        &removed,
    )
    .await?;
    let changes = bindings
        .iter()
        .filter(|(source, registration)| {
            original.official_account_bindings.get(*source) != Some(*registration)
        })
        .map(|(source, registration)| (source.clone(), registration.clone()))
        .collect::<Vec<_>>();
    let local_changes = original
        .official_account_bindings
        .iter()
        .filter(|(source, _)| account_ids.contains(source) && !bindings.contains_key(*source))
        .map(|(source, registration)| (source.clone(), registration.clone()))
        .collect::<Vec<_>>();
    let search_changed = chat_client_tool_search.is_some_and(|value| original.chat_client_tool_search != value);
    let expected_revision = original.chatgpt_plan_service_revision;
    // Slow credential renewal above never holds the service mutation lock.
    let _guard = image_configuration_update_lock().lock().await;
    let next = tokio::task::spawn_blocking(move || {
        let path = local_access_file_path()?;
        let mut published = None;
        update_string_atomic(&path, |current| {
            let mut next: CodexLocalAccessCollection = match current {
                Some(raw) => {
                    serde_json::from_str(raw).map_err(|_| "CHATGPT_PLAN_STORAGE_FAILED")?
                }
                None => original.clone(),
            };
            if next.account_ids != original.account_ids
                || next.official_account_bindings != original.official_account_bindings
                || next.paused_account_ids != original.paused_account_ids
            {
                return Err("CHATGPT_PLAN_SERVICE_CHANGED".into());
            }
            if next.chatgpt_plan_service_revision != expected_revision {
                return Err("CHATGPT_PLAN_SERVICE_CHANGED".into());
            }
            next.antigravity_account_models.extend(antigravity_members.clone());
            next.workbuddy_account_models.extend(workbuddy_members.clone());
            let existing: HashSet<_> = next.account_ids.iter().collect();
            for id in &account_ids {
                if next.antigravity_account_models.contains_key(id) || next.workbuddy_account_models.contains_key(id)
                    || (existing.contains(id) && failed.contains(id)) {
                    if bindings.contains_key(id) {
                        return Err("CHATGPT_PLAN_SOURCE_INVALID".into());
                    }
                    continue;
                }
                if id.starts_with(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)
                    && existing.contains(id)
                    && service_account_paused(&next, id)
                {
                    continue;
                }
                let unchanged = existing.contains(id)
                    && next.official_account_bindings.get(id) == bindings.get(id);
                let Some(account) = codex_account::load_account(id) else {
                    if retain_unreadable_service_member(unchanged, || codex_account::account_storage_status(id)) {
                        logger::log_warn(&format!("[Codex API] 暂时无法读取账号详情，保留原成员: {id}"));
                        continue;
                    }
                    return Err("CHATGPT_PLAN_SOURCE_INVALID".into());
                };
                if !bindings.contains_key(id)
                    && !service_account_paused(&next, id)
                    && !is_local_access_eligible_account(&account)
                {
                    return Err("CHATGPT_PLAN_SERVICE_ACCOUNT_INELIGIBLE".into());
                }
                if !unchanged
                    && next
                        .service_account_identity_fingerprints
                        .get(id)
                        .is_some_and(|expected| {
                            crate::modules::chatgpt_plan::source_identity_fingerprint(&account)
                                .as_ref()
                                != Ok(expected)
                        })
                {
                    return Err("CHATGPT_PLAN_SOURCE_CHANGED".into());
                }
                if bindings.contains_key(id)
                    && !next.service_account_identity_fingerprints.contains_key(id)
                {
                    next.service_account_identity_fingerprints.insert(
                        id.clone(),
                        crate::modules::chatgpt_plan::source_identity_fingerprint(&account)?,
                    );
                }
                if bindings.contains_key(id)
                    && (account.is_api_key_auth()
                        || account.is_agent_identity_auth()
                        || account.is_web_session_auth())
                {
                    return Err("CHATGPT_PLAN_SOURCE_INVALID".into());
                }
            }
            for snapshot in snapshots.values() {
                crate::modules::chatgpt_plan::validate_source_binding_snapshot_for_commit(
                    snapshot,
                )?;
            }
            let removed = next
                .account_ids
                .iter()
                .filter(|id| !account_ids.contains(id))
                .cloned()
                .collect::<HashSet<_>>();
            remove_account_refs_from_collection(&mut next, &removed);
            next.account_ids = account_ids.clone();
            next.antigravity_account_models.retain(|id, _| account_ids.contains(id));
            next.workbuddy_account_models.retain(|id, _| account_ids.contains(id));
            next.official_account_bindings = bindings.clone();
            next.paused_account_ids
                .retain(|id| account_ids.contains(id) && !snapshots.contains_key(id));
            if let Some(mode) = switch_notice_mode { next.switch_notice_mode = mode; }
            if let Some(enabled) = chat_skip_old_reasoning { next.chat_skip_old_reasoning = enabled; }
            if let Some(enabled) = chat_client_tool_search {
                next.chat_client_tool_search = enabled;
            }
            if let Some(enabled) = session_identity_mapping_enabled {
                next.session_identity_mapping_enabled = enabled;
            }
            if let Some(policies) = &image_generation_account_policies {
                for (id, policy) in policies {
                    if account_ids.contains(id) {
                        next.image_generation_account_policies
                            .insert(id.clone(), *policy);
                    }
                }
            }
            if let Some(value) = session_affinity {
                next.session_affinity = value;
                next.session_affinity_default_enabled_migrated = true;
            }
            if let Some(value) = session_affinity_ttl_ms {
                next.session_affinity_ttl_ms =
                    value.clamp(SESSION_AFFINITY_TTL_MIN_MS, SESSION_AFFINITY_TTL_MAX_MS);
            }
            apply_account_usage_priority_ids(
                &mut next,
                backup_account_ids.as_deref(),
                preferred_account_ids.as_deref(),
            );
            enforce_chatgpt_plan_image_policy(&mut next, &[]);
            native_validate_chatgpt_plan_mode(&next, next.gateway_mode)?;
            next.chatgpt_plan_service_revision = next
                .chatgpt_plan_service_revision
                .checked_add(1)
                .ok_or("CHATGPT_PLAN_SERVICE_CHANGED")?;
            next.updated_at = now_ms();
            let content =
                serde_json::to_string_pretty(&next).map_err(|_| "CHATGPT_PLAN_STORAGE_FAILED")?;
            published = Some(next);
            Ok(content)
        })?;
        let next = published.ok_or("CHATGPT_PLAN_STORAGE_FAILED")?;
        let mut runtime = gateway_runtime().blocking_lock();
        if runtime.collection.as_ref().is_none_or(|current| {
            current.chatgpt_plan_service_revision < next.chatgpt_plan_service_revision
        }) {
            sync_runtime_collection(&mut runtime, next.clone());
        }
        Ok::<_, String>(next)
    })
    .await
    .map_err(|_| "CHATGPT_PLAN_STORAGE_FAILED")??;
    emit_local_access_state_updated();
    if !removed.is_empty() {
        restore_removed_local_access_accounts(&removed).await;
    }
    drop(_guard);
    for (source, registration, mode) in changes
        .into_iter()
        .map(|(s, r)| (s, r, "official"))
        .chain(local_changes.into_iter().map(|(s, r)| (s, r, "codex")))
    {
        if let Err(error) =
            crate::modules::chatgpt_plan::remember_service_mode(&registration, Some(&source), mode)
                .await
        {
            logger::log_warn(&format!(
                "[ChatGPT Plan] Member save committed; preference update deferred: {error}"
            ));
        }
        if mode == "official" {
            crate::modules::chatgpt_plan_service::refresh_catalog_in_background(&registration);
        }
    }
    if next.enabled {
        trigger_gateway_reload_in_background("API service members updated");
        if search_changed {
            schedule_account_rule_catalog_refresh();
        }
    }
    Ok(MemberSaveResult {
        state: snapshot_state_without_gateway_reload().await?, skipped_accounts: skipped,
    })
}

/// Background-only migration. A persisted alias alone never transfers an ACL:
/// the independent grant must still prove the same source identity at commit.
pub(crate) async fn migrate_legacy_official_member(id: &str, source: &str) -> Result<(), String> {
    let projection = codex_account::chatgpt_plan_projection_id(id)?;
    let (_, ids) = chatgpt_plan_pool_snapshot().await?;
    if !ids.contains(&projection) {
        return Ok(());
    }
    let association = match crate::modules::chatgpt_plan::validate_source_association_snapshot(
        id, source,
    )
    .await
    {
        Ok(snapshot) => snapshot,
        Err(error) => {
            pause_chatgpt_plan_service_endpoint(&projection).await?;
            return Err(error);
        }
    };
    let _guard = image_configuration_update_lock().lock().await;
    let source = source.to_owned();
    let id = id.to_owned();
    let changed = tokio::task::spawn_blocking(move || {
        let path = local_access_file_path()?;
        let mut published = None;
        update_string_atomic(&path, |current| {
            let collection: CodexLocalAccessCollection =
                serde_json::from_str(current.ok_or("CHATGPT_PLAN_SERVICE_CHANGED")?)
                    .map_err(|_| "CHATGPT_PLAN_STORAGE_FAILED")?;
            if !collection.account_ids.contains(&projection) {
                return Ok(current.unwrap().into());
            }
            if collection.account_ids.contains(&source)
                && collection.official_account_bindings.get(&source) != Some(&id)
            {
                // A newer canonical choice wins. Isolate the ambiguous legacy
                // endpoint without replacing membership, ACL, or its selection.
                if collection.paused_account_ids.contains(&projection) {
                    return Ok(current.unwrap().into());
                }
                let mut next = collection.clone();
                next.paused_account_ids.push(projection.clone());
                next.chatgpt_plan_service_revision = next
                    .chatgpt_plan_service_revision
                    .checked_add(1)
                    .ok_or("CHATGPT_PLAN_SERVICE_CHANGED")?;
                let content = serde_json::to_string_pretty(&next)
                    .map_err(|_| "CHATGPT_PLAN_STORAGE_FAILED")?;
                published = Some(next);
                return Ok(content);
            }
            crate::modules::chatgpt_plan::validate_source_association_snapshot_for_commit(
                &association,
            )?;
            let account =
                codex_account::load_account(&source).ok_or("CHATGPT_PLAN_SOURCE_INVALID")?;
            let old = codex_account::load_account(&projection);
            let paused = collection.paused_account_ids.contains(&projection);
            let mut next = switched_chatgpt_plan_collection_intent(
                &collection,
                &account,
                old.as_ref(),
                Some(&projection),
                false,
                true,
                true,
            )?;
            next.official_account_bindings
                .entry(source.clone())
                .or_insert_with(|| id.clone());
            next.service_account_identity_fingerprints.insert(
                source.clone(),
                crate::modules::chatgpt_plan::source_identity_fingerprint(&account)?,
            );
            if !paused {
                next.paused_account_ids.retain(|entry| entry != &source);
            }
            // Every request revalidates the grant; an expired/removed grant
            // remains unavailable and can never fall through to source OAuth.
            let content =
                serde_json::to_string_pretty(&next).map_err(|_| "CHATGPT_PLAN_STORAGE_FAILED")?;
            published = Some(next);
            Ok(content)
        })?;
        let changed = published.is_some();
        if let Some(next) = published {
            let mut runtime = gateway_runtime().blocking_lock();
            if runtime.collection.as_ref().is_none_or(|c| {
                c.chatgpt_plan_service_revision < next.chatgpt_plan_service_revision
            }) {
                sync_runtime_collection(&mut runtime, next);
            }
        }
        Ok::<_, String>(changed)
    })
    .await
    .map_err(|_| "CHATGPT_PLAN_STORAGE_FAILED")??;
    if changed {
        emit_local_access_state_updated();
    }
    Ok(())
}
