// Native management and diagnostics share the host's bounded, redacted persistence.
#[path = "codex_local_access_native_quota_plans.rs"]
mod official_quota_plans;
#[path = "codex_local_access_acp_quota.rs"]
mod acp_pool_quota;
pub(crate) use acp_pool_quota::injection_member_quota;
use crate::modules::codex_native_api::diagnostics::{
    DiagnosticContext as NativeDiagnosticContext, ManagementRequest as NativeManagementRequest,
};

static NATIVE_DIAGNOSTIC_EVENTS: std::sync::LazyLock<
    Mutex<std::collections::VecDeque<CodexLocalAccessRequestDetail>>,
> = std::sync::LazyLock::new(|| Mutex::new(std::collections::VecDeque::new()));
static NATIVE_DIAGNOSTIC_WORKERS: std::sync::LazyLock<Arc<Semaphore>> =
    std::sync::LazyLock::new(|| Arc::new(Semaphore::new(4)));
static NATIVE_DIAGNOSTIC_DROPPED: AtomicU64 = AtomicU64::new(0);
static NATIVE_SPEED_REVISION: std::sync::LazyLock<TokioMutex<(u64, String)>> =
    std::sync::LazyLock::new(|| TokioMutex::new((0, String::new())));

pub(crate) fn native_request_payload_logging_enabled() -> bool {
    REQUEST_PAYLOAD_LOGGING_ENABLED.load(Ordering::SeqCst)
}

fn native_diagnostic_detail(
    context: NativeDiagnosticContext,
    capture_payloads: bool,
) -> CodexLocalAccessRequestDetail {
    let mut detail = CodexLocalAccessRequestDetail {
        request_id: context.request_id,
        client_identity_captured: context.client_identity_captured,
        client_session_id: context.client_session_id,
        client_thread_id: context.client_thread_id,
        client_identity_metadata_captured: context.client_identity_metadata_captured,
        client_installation_id: context.client_installation_id,
        client_chatgpt_account_id: context.client_chatgpt_account_id,
        first_response_ms: context.first_response_ms,
        failure_phase: context.failure_phase,
        captured_at_ms: context.started_at_ms,
        connection_recovery: context.connection_recovery.map(|recovery| *recovery),
        truncated: context.truncated
            || context.attempts.len() > REQUEST_DIAGNOSTICS_MAX_ATTEMPTS
            || context.payloads.len() > REQUEST_DIAGNOSTICS_MAX_PAYLOADS,
        attempts: context
            .attempts
            .into_iter()
            .take(REQUEST_DIAGNOSTICS_MAX_ATTEMPTS)
            .map(|item| CodexLocalAccessRequestAttempt {
                client_outcome: item.client_outcome,
                account_quota_note: None,
                client_reasoning: item.client_reasoning,
                upstream_reasoning: item.upstream_reasoning,
                session_affinity: item.session_affinity,
                image_request: item.image_request,
                authorization_route: item.authorization_route,
                service_tier_adaptation: item.service_tier_adaptation,
                authorization_fallback: item.authorization_fallback.map(|trace| {
                    crate::models::codex_local_access::CodexLocalAccessAuthorizationFallbackTrace {
                        reason: trace.reason,
                        trigger_stage: trace.trigger_stage,
                        from_account_id: trace.from_account_id,
                        to_account_id: trace.to_account_id,
                        from_route: trace.from_route,
                        to_route: trace.to_route,
                        status: trace.status,
                        error_code: trace.error_code,
                        error_message: trace.error_message,
                    }
                }),
                upstream_request_id: item.upstream_request_id,
                sequence: item.sequence,
                transport_error: item.transport_error,
                transport_pool_retired: item.transport_pool_retired,
                transport_http1_fallback: item.transport_http1_fallback,
                upstream_http_version: item.upstream_http_version,
                upstream_identity_captured: item.upstream_identity_captured,
                upstream_session_id: item.upstream_session_id,
                upstream_thread_id: item.upstream_thread_id,
                upstream_identity_metadata_captured: item.upstream_identity_metadata_captured,
                upstream_installation_id: item.upstream_installation_id,
                upstream_chatgpt_account_id: item.upstream_chatgpt_account_id,
                account_identity: item.account_identity,
                account_id: item.account_id,
                account_email: item.account_email,
                model_id: item.model_id,
                response_model: item.response_model,
                client_sent_top_p: item.client_sent_top_p,
                observed_top_p: item.observed_top_p,
                top_p_drift_warning: item.top_p_drift_warning,
                request_size: item.request_size,
                upstream_request_bytes: item.upstream_request_bytes,
                responses_history_rejection: item.responses_history_rejection,
                quota_failover: item.quota_failover,
                overload_retry: item.overload_retry,
                transport: item.transport,
                started_at_ms: item.started_at_ms,
                latency_ms: item.latency_ms,
                status: item.status,
                success: item.success,
                error_category: item.error_category,
                error_message: item.error_message,
                failure_phase: item.failure_phase,
                capability_fallback: item.capability_fallback.map(|trace| {
                    crate::models::codex_local_access::CodexLocalAccessCapabilityFallbackTrace {
                        reason: trace.reason,
                        capabilities: trace.capabilities,
                        from_account_id: trace.from_account_id,
                        from_model: trace.from_model,
                        to_account_id: trace.to_account_id,
                        to_model: trace.to_model,
                    }
                }),
            })
            .collect(),
        payloads: if capture_payloads {
            context
                .payloads
                .into_iter()
                .take(REQUEST_DIAGNOSTICS_MAX_PAYLOADS)
                .filter_map(|item| {
                    let stage = match item.stage.as_str() {
                        "client" | "client_request" => "client",
                        "upstream" | "upstream_request" => "upstream",
                        _ => return None,
                    };
                    // Never mark an unredacted, truncated string as trusted. The host normalizer
                    // parses/redacts complete JSON; other formats and oversized input are omitted.
                    let oversized = item.body.len() > 256 * 1024;
                    Some(CodexLocalAccessRequestPayload {
                        stage: stage.into(),
                        attempt_sequence: item.attempt_sequence,
                        transport: item.transport,
                        content_type: item.content_type,
                        headers: item.headers,
                        body: if oversized {
                            "\"[omitted: input exceeds diagnostic limit]\"".into()
                        } else {
                            item.body
                        },
                        truncated: false,
                        original_bytes: item.original_bytes,
                        sha256: String::new(),
                    })
                })
                .collect()
        } else {
            Vec::new()
        },
    };
    detail = normalize_request_diagnostics(detail);
    detail
}

#[test]
fn client_outcome_roundtrips_without_payload_capture() {
    use crate::modules::codex_native_api::diagnostics::{ClientOutcome, DiagnosticAttempt};
    let mut context = NativeDiagnosticContext::default();
    context.request_id = "fixture-client-outcome".into();
    context.started_at_ms = now_ms();
    context.attempts.push(DiagnosticAttempt {
        sequence: 1,
        transport: "http".into(),
        status: Some(504),
        client_outcome: Some(ClientOutcome {
            status: 429,
            code: "usage_limit_reached".into(),
            local_rejection: true,
        }),
        ..Default::default()
    });
    let detail = native_diagnostic_detail(context, false);
    let id = detail.request_id.clone();
    let db = Connection::open_in_memory().unwrap();
    insert_request_diagnostic(&db, detail).unwrap();
    let saved = read_request_diagnostic(&db, &id).unwrap().unwrap();
    assert!(saved.payloads.is_empty());
    assert_eq!(saved.attempts[0].status, Some(504));
    let final_error = saved.attempts[0].client_outcome.as_ref().unwrap();
    assert_eq!(final_error.status, 429);
    assert!(final_error.local_rejection);
    assert_eq!(final_error.code, "usage_limit_reached");
}

pub(crate) fn native_rejection_diagnostic(context: NativeDiagnosticContext) -> CodexLocalAccessRequestDetail {
    // Only client correlation and typed unsent-connection metadata cross this path.
    CodexLocalAccessRequestDetail {
        request_id: context.request_id,
        client_identity_captured: context.client_identity_captured,
        client_session_id: context.client_session_id,
        client_thread_id: context.client_thread_id,
        captured_at_ms: context.started_at_ms,
        failure_phase: context.failure_phase,
        connection_recovery: context.connection_recovery.map(|recovery| *recovery),
        truncated: context.truncated,
        ..Default::default()
    }
}

/// Fire-and-forget only optional diagnostics; usage persistence retains its existing guarantee.
fn native_record_diagnostic(mut context: NativeDiagnosticContext) {
    if context.request_id.trim().is_empty() || context.request_id.len() > 256 {
        return;
    }
    let capture = native_request_payload_logging_enabled();
    if !capture {
        context.payloads.clear();
    }
    let Ok(permit) = NATIVE_DIAGNOSTIC_WORKERS.clone().try_acquire_owned() else {
        NATIVE_DIAGNOSTIC_DROPPED.fetch_add(1, Ordering::Relaxed);
        return;
    };
    let payload_epoch = REQUEST_DIAGNOSTICS_PAYLOAD_EPOCH.load(Ordering::SeqCst);
    let log_epoch = REQUEST_LOG_WRITE_EPOCH.load(Ordering::SeqCst);
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let detail = native_diagnostic_detail(context, capture);
        if log_epoch != REQUEST_LOG_WRITE_EPOCH.load(Ordering::SeqCst)
            || detail.captured_at_ms <= REQUEST_LOG_RECORDS_CLEARED_BEFORE.load(Ordering::SeqCst)
        {
            return;
        }
        queue_request_diagnostics_at_epoch(detail.clone(), payload_epoch, log_epoch);
        if let Ok(mut events) = NATIVE_DIAGNOSTIC_EVENTS.lock() {
            if events.len() >= 32 {
                events.pop_front();
                NATIVE_DIAGNOSTIC_DROPPED.fetch_add(1, Ordering::Relaxed);
            }
            events.push_back(detail);
        }
    });
}

fn native_diagnostic_events() -> Value {
    let events = NATIVE_DIAGNOSTIC_EVENTS
        .lock()
        .map(|mut events| {
            let count = events.len().min(8);
            events
                .drain(..count)
                .filter_map(|mut detail| {
                    if detail.captured_at_ms
                        <= REQUEST_LOG_RECORDS_CLEARED_BEFORE.load(Ordering::SeqCst)
                    {
                        return None;
                    }
                    prepare_request_diagnostic_payloads(
                        &mut detail,
                        native_request_payload_logging_enabled(),
                        REQUEST_DIAGNOSTICS_PAYLOAD_CLEARED_BEFORE.load(Ordering::SeqCst),
                    );
                    Some(detail)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    json!({"events": events, "dropped": NATIVE_DIAGNOSTIC_DROPPED.load(Ordering::Relaxed)})
}

fn native_management_permission(
    caller: &native_contract::Caller,
    request: &NativeManagementRequest,
) -> Result<(), native_contract::ServiceError> {
    if request.requires_internal_key() && caller.id != NATIVE_INTERNAL_CALLER {
        return Err(native_error(
            403,
            "permission_denied",
            "Internal management key required",
        ));
    }
    if matches!(
        request,
        NativeManagementRequest::ServiceTier {
            loopback: false,
            ..
        }
    ) {
        return Err(native_error(
            403,
            "permission_denied",
            "Local management connection required",
        ));
    }
    Ok(())
}

fn native_management_scope(
    collection: &CodexLocalAccessCollection,
    caller: &native_contract::Caller,
) -> Result<Vec<String>, native_contract::ServiceError> {
    let key = native_caller_key(collection, caller)?;
    let mut scope = native_scoped_account_ids(collection, key);
    if caller.id == NATIVE_INTERNAL_CALLER {
        scope.extend(internal_api_account_ids());
    }
    scope.sort();
    scope.dedup();
    Ok(scope)
}

async fn reset_native_scheduler_accounts(
    bridge: &NativeHostBridge,
    selected: &HashSet<String>,
) -> Result<(), String> {
    bridge.cooldowns.lock()
        .map_err(|_| "Account state is unavailable".to_string())?
        .retain(|key, _| !selected.contains(&key.account));
    bridge.bindings.lock().await.remove_accounts(selected);
    if let Ok(mut clients) = bridge.clients.lock() {
        clients.retain_accounts(|account| !selected.contains(account));
    }
    Ok(())
}

fn native_scoped_reset_ids(
    scope: &[String],
    requested: Vec<String>,
) -> Result<Vec<String>, native_contract::ServiceError> {
    let mut selected = requested
        .into_iter()
        .filter(|id| scope.contains(id))
        .collect::<Vec<_>>();
    selected.sort();
    selected.dedup();
    if selected.is_empty() {
        return Err(native_error(
            404,
            "account_not_found",
            "No matching accounts found",
        ));
    }
    Ok(selected)
}

async fn native_management(
    bridge: &NativeHostBridge,
    caller: &native_contract::Caller,
    request: NativeManagementRequest,
) -> Result<Value, native_contract::ServiceError> {
    native_management_permission(caller, &request)?;
    if let Some(result)=forward_remote_key_view(bridge,caller,&request).await {return result;}
    match request {
        NativeManagementRequest::Connection => native_remote_connection(bridge, caller).await,
        NativeManagementRequest::Usage { range } => native_remote_usage(caller, &range).await,
        NativeManagementRequest::KeyStats { query } => native_remote_key_query(caller,query,false).await,
        NativeManagementRequest::KeyRequests { query } => native_remote_key_query(caller,query,true).await,
        NativeManagementRequest::KeySession { query } => native_remote_key_resource(caller,query,"session").await,
        NativeManagementRequest::DiagnosticsConfig { enabled } => {
            // Compatibility ACK for the host's already-persisted setting, not a second writer.
            // Reject stale retries rather than overwrite a newer local preference.
            if enabled != native_request_payload_logging_enabled() {
                return Err(native_error(
                    409,
                    "stale_diagnostic_update",
                    "A newer diagnostic preference is active",
                ));
            }
            Ok(json!({"requestPayloadLogging": enabled}))
        }
        NativeManagementRequest::DiagnosticsEvents => Ok(native_diagnostic_events()),
        NativeManagementRequest::ServiceTier {
            speed, revision, ..
        } => {
            if revision == 0 || !matches!(speed.as_str(), "standard" | "fast" | "ultrafast") {
                return Err(native_error(
                    400,
                    "invalid_request",
                    "Invalid API service speed",
                ));
            }
            let mut current = NATIVE_SPEED_REVISION.lock().await;
            if revision < current.0 || (revision == current.0 && speed != current.1) {
                return Err(native_error(
                    409,
                    "stale_speed_update",
                    "A newer API service speed is active",
                ));
            }
            let expected = speed.clone();
            let saved = tokio::task::spawn_blocking(
                crate::modules::codex_speed::get_api_service_app_speed_config,
            )
            .await
            .map_err(|_| native_error(503, "service_unavailable", "Cannot read API speed"))?
            .map_err(|_| native_error(503, "service_unavailable", "Cannot read API speed"))?;
            let saved = saved.speed.as_str();
            if expected != saved {
                return Err(native_error(
                    409,
                    "stale_speed_update",
                    "The persisted API service speed has changed",
                ));
            }
            *current = (revision, speed.clone());
            Ok(json!({"speed": speed, "revision": revision}))
        }
        NativeManagementRequest::Quota => {
            let collection = bridge.collection().await?;
            // ACP source IDs are not Codex account filenames. Partition only
            // after applying the caller's key scope and pause state.
            let (platform_ids, scope): (Vec<_>, Vec<_>) = native_management_scope(&collection, caller)?
                .into_iter().partition(|id| injection_acp_member(id).is_some());
            let original_accounts = native_load_accounts(scope.clone()).await?;
            let mut official_plans = official_quota_plans::load(&original_accounts).await;
            // The canonical source is already within this key's scope. Display
            // its measured quota, while health comes from the selected grant.
            for source in &original_accounts {
                if collection.official_account_bindings.contains_key(&source.id) {
                    official_plans.insert(source.id.clone(), official_quota_plans::DisplayAccount::from_source(source));
                }
            }
            let accounts = bridge.load_routing_accounts(scope.clone(), caller.id != NATIVE_INTERNAL_CALLER).await?;
            let mut cooling: HashSet<String> = bridge
                .cooldowns
                .lock()
                .map_err(|_| {
                    native_error(503, "service_unavailable", "Account state is unavailable")
                })?
                .iter()
                .filter(|(_, state)| state.until > Instant::now())
                .map(|(key, _)| key.account.clone())
                .collect();
            let now = chrono::Utc::now();
            let now_ms = now.timestamp_millis();
            // Include the account-level quota cooldowns used by routing.
            cooling.extend(
                accounts
                    .iter()
                    .filter(|account| {
                        pool_account_quota_cooldown(&collection, account, now_ms)
                            .is_some_and(|quota| quota.active(now_ms))
                    })
                    .map(|account| account.id.clone()),
            );
            let now = now.timestamp();
            let mut summary = native_quota_summary(
                &scope,
                &accounts,
                &cooling,
                now,
                &official_plans,
            );
            if !platform_ids.is_empty() {
                summary["resumeReady"] = Value::Null;
                summary["resumeResetAt"] = Value::Null;
                summary["acpPools"] = Value::Array(acp_pool_quota::summaries(&platform_ids, &cooling).await?);
            }
            summary["providerQuotas"] = json!(crate::modules::codex_provider_pool_quota::scoped_rows(
                &scope,
                &original_accounts,
                now,
                crate::modules::codex_quota::relay_balance_disabled(),
            ));
            Ok(summary)
        }
        NativeManagementRequest::ResetAuth { account_ids }
        | NativeManagementRequest::ResetScheduler { account_ids } => {
            let collection = bridge.collection().await?;
            let scope = native_management_scope(&collection, caller)?;
            let selected = native_scoped_reset_ids(&scope, account_ids)?;
            let existing: HashSet<String> = native_load_accounts(selected.clone())
                .await?
                .into_iter()
                .map(|account| account.id)
                .collect();
            let selected = selected
                .into_iter()
                .filter(|id| existing.contains(id))
                .collect::<Vec<_>>();
            if selected.is_empty() {
                return Err(native_error(
                    404,
                    "account_not_found",
                    "No matching accounts found",
                ));
            }
            reset_native_scheduler_accounts(bridge, &existing).await
                .map_err(|error| native_error(503, "service_unavailable", &error))?;
            {
                let mut runtime = gateway_runtime().lock().await;
                clear_runtime_account_health(&mut runtime, &selected, false);
                clear_runtime_quota_cooldowns(&mut runtime, &selected);
                runtime
                    .recovery_suppressed_accounts
                    .retain(|id, _| !existing.contains(id));
            }
            emit_local_access_state_updated();
            Ok(
                json!({"status":"ok", "reset":selected.len(), "authReset":selected.len(), "schedulerReset":selected.len(), "accountIds":selected}),
            )
        }
    }
}

fn native_quota_summary(
    scope: &[String],
    accounts: &[CodexAccount],
    cooling: &HashSet<String>,
    now: i64,
    official_plans: &HashMap<String, official_quota_plans::DisplayAccount>,
) -> Value {
    let by_id = accounts
        .iter()
        .map(|account| (account.id.as_str(), account))
        .collect::<HashMap<_, _>>();
    let mut response = json!({"version":1,"scope":"api_key_account_pool","accountCount":0,"includedAccountCount":0,"missingAccountCount":0,"availableAccountCount":0,"abnormalAccountCount":0,"cooldownAccountCount":0,"stale":false});
    let (mut count, mut included, mut missing, mut available, mut abnormal, mut cooldown) =
        (0, 0, 0, 0, 0, 0);
    let (mut total, mut weekly, mut hourly): (Option<i64>, Option<i64>, Option<i64>) =
        (None, None, None);
    let (mut weekly_capacity, mut hourly_capacity): (Option<i64>, Option<i64>) = (None, None);
    let mut updated_at = 0;
    let mut stale = false;
    let mut exhausted = 0;
    let mut ready = false;
    let mut mixed = false;
    let mut earliest: Option<i64> = None;
    let mut plans: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
    // Group only the key-visible channels. A validated official association
    // contributes display metadata, never another account's channel health.
    let mut groups: std::collections::BTreeMap<&str, Vec<(&str, Option<&CodexAccount>)>> =
        std::collections::BTreeMap::new();
    let mut seen = HashSet::new();
    for id in scope {
        if !seen.insert(id.as_str()) {
            continue;
        }
        let account = by_id.get(id.as_str()).copied();
        let source = account
            .filter(|account| codex_account::is_chatgpt_plan_account(account))
            .and_then(|_| official_plans.get(id))
            .map(|display| display.source_id.as_str())
            .unwrap_or(id.as_str());
        groups.entry(source).or_default().push((id, account));
    }
    for (source, channels) in groups {
        let original = channels
            .iter()
            .find_map(|(id, account)| (*id == source).then_some(*account).flatten());
        let display = original
            .filter(|account| !codex_account::is_chatgpt_plan_account(account))
            .map(official_quota_plans::DisplayAccount::from_source)
            .or_else(|| {
                channels.iter().find_map(|(id, account)| {
                    account
                        .filter(|account| codex_account::is_chatgpt_plan_account(account))
                        .and_then(|_| official_plans.get(*id))
                        .cloned()
                })
            });
        let api_key = channels.iter().all(|(_, account)| {
            account.is_some_and(|account| {
                account.is_api_key_auth() && !codex_account::is_chatgpt_plan_account(account)
            })
        });
        let name = if api_key {
            "API_KEY".to_owned()
        } else {
            display
                .as_ref()
                .and_then(|display| display.plan.clone())
                .unwrap_or_else(|| {
                    if channels.iter().any(|(_, account)| {
                        account.is_some_and(codex_account::is_chatgpt_plan_account)
                    }) {
                        "ChatGPT".into()
                    } else {
                        "UNKNOWN".into()
                    }
                })
        };
        let plan = plans
            .entry(name.clone())
            .or_insert_with(|| json!({"plan":name,"count":0}));
        plan["count"] = json!(plan["count"].as_u64().unwrap_or(0) + 1);
        if api_key {
            mixed = true;
            continue;
        }
        count += 1;
        let has_healthy_official = channels.iter().any(|(id, account)| {
            account.is_some_and(|account| {
                codex_account::is_chatgpt_plan_account(account)
                    && !cooling.contains(*id)
                    && !account.requires_reauth
                    && account.quota_error.is_none()
            })
        });
        let channel_cooling = channels.iter().any(|(id, _)| cooling.contains(*id));
        let quota = display.as_ref().and_then(|display| display.quota.as_ref());
        let Some(quota) = quota else {
            missing += 1;
            if has_healthy_official {
                available += 1;
            } else if channel_cooling {
                cooldown += 1;
            } else {
                abnormal += 1;
            }
            continue;
        };
        let mut first = (quota.hourly_window_present != Some(false)
            && (0..=100).contains(&quota.hourly_percentage))
        .then_some((
            i64::from(quota.hourly_percentage),
            quota.hourly_window_minutes.unwrap_or(300),
        ));
        let second = (quota.weekly_window_present != Some(false)
            && (0..=100).contains(&quota.weekly_percentage))
        .then_some((
            i64::from(quota.weekly_percentage),
            quota.weekly_window_minutes.unwrap_or(10080),
        ));
        if second.is_some_and(|(value, _)| value == 0) {
            first = first.map(|(_, duration)| (0, duration));
        }
        let value = match (first, second) {
            (Some(a), Some(b)) => Some(if a.1 <= b.1 { a.0 } else { b.0 }),
            (Some(a), None) | (None, Some(a)) => Some(a.0),
            _ => None,
        };
        let Some(value) = value else {
            missing += 1;
            if has_healthy_official {
                available += 1;
            } else if channel_cooling {
                cooldown += 1;
            } else {
                abnormal += 1;
            }
            continue;
        };
        total = Some(total.unwrap_or(0) + value);
        for (window, fallback) in [(first, "5h"), (second, "weekly")] {
            let Some((value, minutes)) = window else { continue; };
            // Use the menu bar's actual-duration buckets. In particular, a Free
            // account's multi-week window is not extra weekly quota/capacity.
            let (key, _, _) = api_service_window_bucket(Some(minutes), fallback);
            let (field, aggregate, capacity) = match key.as_str() {
                "weekly" => ("weeklyRemainingPercent", &mut weekly, &mut weekly_capacity),
                "5h" => ("fiveHourRemainingPercent", &mut hourly, &mut hourly_capacity),
                _ => continue,
            };
            *aggregate = Some(aggregate.unwrap_or(0) + value);
            *capacity = Some(capacity.unwrap_or(0) + 100);
            plan[field] = json!(plan[field].as_i64().unwrap_or(0) + value);
        }
        included += 1;
        let channel_available = channels.iter().any(|(id, account)| {
            account.is_some_and(|account| {
                !cooling.contains(*id)
                    && codex_account::api_account_auth_allows_routing(account)
                    && account.quota_error.is_none()
            })
        });
        // Do not infer exhaustion from cooldowns or missing quota. Both windows
        // must permit a turn, and a reset timestamp alone never triggers a send.
        if [first, second].into_iter().flatten().any(|(pct, _)| pct == 0) {
            exhausted += 1;
            let reset = [
                (quota.hourly_window_present, quota.hourly_percentage, quota.hourly_reset_time),
                (quota.weekly_window_present, quota.weekly_percentage, quota.weekly_reset_time),
            ].into_iter().filter(|(present, pct, _)| *present != Some(false) && *pct == 0)
                .filter_map(|(_, _, at)| at.filter(|t| *t > now)).max();
            if let Some(at) = reset { earliest = Some(earliest.map_or(at, |old| old.min(at))); }
        } else if channel_available {
            ready = true;
        }
        if channel_available {
            available += 1;
        } else if channel_cooling {
            cooldown += 1;
        } else {
            abnormal += 1;
        }
        if let Some(at) = display
            .as_ref()
            .and_then(|display| display.usage_updated_at)
        {
            updated_at = updated_at.max(at);
            stale |= now.saturating_sub(at) > 900 || at > now;
        } else {
            stale = true;
        }
    }
    for (field, value) in [
        ("accountCount", count),
        ("includedAccountCount", included),
        ("missingAccountCount", missing),
        ("availableAccountCount", available),
        ("abnormalAccountCount", abnormal),
        ("cooldownAccountCount", cooldown),
    ] {
        response[field] = json!(value);
    }
    if count == 0 {
        weekly_capacity = Some(0);
        hourly_capacity = Some(0);
    }
    for (field, value) in [
        ("remainingPercent", total),
        ("weeklyRemainingPercent", weekly),
        ("fiveHourRemainingPercent", hourly),
        ("weeklyCapacityPercent", weekly_capacity),
        ("fiveHourCapacityPercent", hourly_capacity),
    ] {
        if let Some(value) = value {
            response[field] = json!(value);
        }
    }
    if updated_at > 0 {
        response["updatedAt"] = json!(updated_at);
    }
    response["stale"] = json!(stale);
    if !mixed && !stale && count > 0 && missing == 0 && (ready || exhausted == count) {
        response["resumeReady"] = json!(ready);
        response["resumeResetAt"] = json!(earliest);
    }
    response["plans"] = json!(plans.into_values().collect::<Vec<_>>());
    response
}

#[cfg(test)]
#[path = "codex_local_access_native_quota_window_tests.rs"]
mod native_quota_window_tests;

#[test]
fn quota_resume_requires_fresh_complete_subscription_pool() {
    let mut account = CodexAccount::new(
        "a".into(),
        "fixture@example.invalid".into(),
        crate::models::codex::CodexTokens {
            access_token: "fixture".into(),
            refresh_token: None,
            id_token: "fixture".into(),
        },
    );
    account.usage_updated_at = Some(1900);
    account.quota = Some(serde_json::from_value(json!({
        "hourly_percentage":0, "hourly_window_minutes":10080, "hourly_reset_time":3000,
        "weekly_percentage":50, "weekly_window_minutes":300
    })).unwrap());
    let summary = |accounts: &[CodexAccount], now| {
        let scope = accounts.iter().map(|account| account.id.clone()).collect::<Vec<_>>();
        native_quota_summary(&scope, accounts, &HashSet::new(), now, &HashMap::new())
    };
    let empty = summary(&[account.clone()], 2000);
    assert_eq!(empty["resumeReady"], false);
    assert_eq!(empty["resumeResetAt"], 3000);
    assert!(summary(&[account.clone()], 3000)["resumeReady"].is_null());
    let mut other = account.clone();
    other.id = "b".into();
    other.quota.as_mut().unwrap().hourly_percentage = 80;
    assert_eq!(summary(&[account.clone(), other.clone()], 2000)["resumeReady"], true);
    other.quota = None;
    assert!(summary(&[account.clone(), other.clone()], 2000)["resumeReady"].is_null());
    other.auth_mode = CodexAuthMode::Apikey;
    other.openai_api_key = Some("fixture".into());
    assert!(summary(&[account, other], 2000)["resumeReady"].is_null());
}

#[test]
fn top_p_observation_persists_via_attempts_json_and_stays_legacy_compatible() {
    // 1) Legacy JSON without top_p fields deserializes cleanly.
    let legacy_attempt: CodexLocalAccessRequestAttempt = serde_json::from_value(json!({
        "sequence": 1,
        "accountId": "legacy-acct",
        "modelId": "gpt-5.4",
        "transport": "http",
        "startedAtMs": 1700000000000_i64,
        "latencyMs": 100,
        "status": 200,
        "success": true
    }))
    .unwrap();
    assert!(!legacy_attempt.client_sent_top_p);
    assert_eq!(legacy_attempt.observed_top_p, None);
    assert!(!legacy_attempt.top_p_drift_warning);

    let legacy_event: CodexLocalAccessUsageEvent = serde_json::from_value(json!({
        "timestamp": 1700000000000_i64,
        "requestId": "req-legacy",
        "accountId": "legacy-acct",
        "modelId": "gpt-5.4",
        "success": true
    }))
    .unwrap();
    assert!(!legacy_event.client_sent_top_p);
    assert_eq!(legacy_event.observed_top_p, None);
    assert!(!legacy_event.top_p_drift_warning);

    // 2) End-to-end DB roundtrip via existing attempts_json without schema changes.
    let conn = open_local_access_logs_db_once(std::path::Path::new(":memory:"), true).unwrap();
    for (req_id, client_sent, observed, expect_warn) in [
        ("req-top-p-drift", false, Some(0.98), true),
        ("req-top-p-normal", false, Some(1.0), false),
        ("req-top-p-client", true, Some(0.98), false),
    ] {
        let mut ctx = NativeDiagnosticContext::default();
        ctx.request_id = req_id.into();
        ctx.started_at_ms = 1_700_000_000_000;
        ctx.attempts.push(crate::modules::codex_native_api::diagnostics::DiagnosticAttempt {
            sequence: 1,
            account_id: "acct-top-p".into(),
            model_id: "gpt-5.4".into(),
            transport: "http".into(),
            started_at_ms: 1_700_000_000_000,
            latency_ms: 50,
            status: Some(200),
            success: true,
            client_sent_top_p: client_sent,
            observed_top_p: observed,
            // Deliberately pass wrong flag for client_sent=true to verify normalizer enforces truth.
            top_p_drift_warning: true,
            ..Default::default()
        });
        let detail = native_diagnostic_detail(ctx, false);
        assert_eq!(detail.attempts[0].client_sent_top_p, client_sent);
        assert_eq!(detail.attempts[0].observed_top_p, observed);
        assert_eq!(detail.attempts[0].top_p_drift_warning, expect_warn);
        insert_request_diagnostic(&conn, detail).unwrap();

        let event = CodexLocalAccessUsageEvent {
            request_id: req_id.into(),
            account_id: "acct-top-p".into(),
            model_id: "gpt-5.4".into(),
            timestamp: 1_700_000_000_000,
            success: true,
            http_status: Some(200),
            ..Default::default()
        };
        insert_local_access_usage_event(&conn, &event).unwrap();
        crate::modules::codex_request_summary::refresh_request(&conn, req_id).unwrap();

        let auth_select = request_logs_authorization_fallback_select(&conn).unwrap();
        let sql = format!("SELECT request_logs.*, {auth_select} FROM request_logs WHERE request_id = ?1");
        let loaded = conn.query_row(&sql, [req_id], usage_event_from_row).unwrap();
        assert_eq!(loaded.client_sent_top_p, client_sent, "{req_id}");
        assert_eq!(loaded.observed_top_p, observed, "{req_id}");
        assert_eq!(loaded.top_p_drift_warning, expect_warn, "{req_id}");

        let summary_json: String = conn
            .query_row(
                "SELECT data_json FROM request_display_summaries WHERE request_id = ?1",
                [req_id],
                |row| row.get(0),
            )
            .unwrap();
        let summary: Value = serde_json::from_str(&summary_json).unwrap();
        assert_eq!(summary["observedTopP"].as_f64(), observed, "{req_id}");
        assert_eq!(summary["clientSentTopP"].as_bool(), Some(client_sent), "{req_id}");
        assert_eq!(summary.get("topPDriftWarning").and_then(Value::as_bool).unwrap_or(false), expect_warn, "{req_id}");
    }

    // 3) Runtime account health snapshot exposes warning-only top_p without affecting availability.
    let mut runtime = GatewayRuntime::default();
    let collection: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled": true,
        "port": 1455,
        "apiKey": "fixture",
        "accountIds": ["acct-top-p"],
        "createdAt": 1,
        "updatedAt": 2
    }))
    .unwrap();
    runtime.collection = Some(collection);
    let health = runtime.account_health.entry("acct-top-p".into()).or_default();
    health.last_observed_top_p = Some(0.98);
    health.last_observed_top_p_at = Some(1_700_000_000_000);
    health.top_p_drift_warning = true;
    let snapshot = build_account_health_snapshot(&runtime);
    assert_eq!(snapshot.len(), 1);
    assert!(snapshot[0].available, "top_p drift warning must never disable account");
    assert_eq!(snapshot[0].consecutive_failures, 0);
    assert!(snapshot[0].cooldowns.is_empty());
    assert_eq!(snapshot[0].last_observed_top_p, Some(0.98));
    assert!(snapshot[0].top_p_drift_warning);
}
