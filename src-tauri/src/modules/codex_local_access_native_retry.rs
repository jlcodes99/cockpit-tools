// A 429 on one account must not extend an unrelated transport or auth cooldown.
#[derive(Clone, Copy)]
struct NativeRetryWait {
    delay: Duration,
    quota_limited: bool,
}

impl NativeRetryWait {
    fn new(quota: Duration, soft: Duration) -> Self {
        Self { delay: quota.max(soft), quota_limited: !quota.is_zero() && quota >= soft }
    }

    fn earlier(self, other: Self) -> Self {
        if (self.delay, !self.quota_limited) <= (other.delay, !other.quota_limited) {
            self
        } else {
            other
        }
    }

    fn within(self, configured: Duration, maximum: Duration) -> Option<Duration> {
        let limit = if self.quota_limited { maximum } else { configured.min(maximum) };
        (self.delay <= limit).then_some(self.delay)
    }
}

#[test]
fn native_extended_wait_only_follows_quota() {
    let sec = Duration::from_secs;
    let max = native_contract::recoverable_route_cooldown_wait_limit(sec(10));
    let quota = NativeRetryWait::new(sec(90), sec(15));
    let soft = NativeRetryWait::new(sec(0), sec(30));
    assert_eq!(quota.within(sec(10), max), Some(sec(90)));
    assert_eq!(quota.earlier(soft).within(sec(10), max), None);
    assert_eq!(NativeRetryWait::new(sec(15), sec(30)).within(sec(10), max), None);
    assert_eq!(NativeRetryWait::new(sec(0), sec(8)).within(sec(10), max), Some(sec(8)));
    assert_eq!(NativeRetryWait::new(sec(301), sec(0)).within(sec(10), max), None);
    assert_eq!(quota.within(sec(10), sec(10)), None);
}

async fn native_retry_cooldown_wait(
    host: &NativeHostBridge,
    caller: &native_contract::Caller,
    request: native_contract::RouteRequest,
    max_wait: Duration,
) -> Result<Option<Duration>, native_contract::ServiceError> {
    let collection = host.collection().await?;
    let key = native_caller_key(&collection, caller)?;
    if matches!(
        request.auxiliary.as_deref(),
        Some("images.generations" | "images.edits")
    ) {
        return native_image_retry_cooldown_wait(host, caller, &collection, key, request, max_wait)
            .await;
    }
    let model = native_model_for_key(&collection, key, &request.model)?;
    let plan = native_model_route_plan(&collection, key, &model)?;
    let ids = if caller.id == NATIVE_INTERNAL_CALLER {
        request
            .target_account_id
            .clone()
            .filter(|id| internal_api_account_ids().contains(id))
            .into_iter()
            .collect()
    } else {
        if request.target_account_id.is_some() {
            return Err(native_error(
                403,
                "account_not_allowed",
                "Target account header is reserved for internal callers",
            ));
        }
        plan.account_ids.clone()
    };
    let mut accounts = host
        .load_routing_accounts(ids, caller.id != NATIVE_INTERNAL_CALLER && !plan.provider)
        .await?;
    let _ = native_official_preflight_fallbacks(
        host,
        caller,
        &collection,
        key,
        &plan,
        &request,
        &mut accounts,
    )
    .await;
    let mut candidates = Vec::new();
    for account in accounts {
        if (caller.id != NATIVE_INTERNAL_CALLER
            && (service_account_paused(&collection, &account.id) || account.frozen))
            || !native_eligible(&account)
            || !native_auxiliary_eligible(&account, request.auxiliary.as_deref())
            || request.excluded_account_ids.contains(&account.id)
            || account.official_registration_id.as_ref().is_some_and(|id| {
                request.excluded_account_ids.contains(&format!(
                    "{}{id}",
                    codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX
                ))
            })
            || request.preferred_account_id.as_ref().is_some_and(|id| {
                id != &account.id
                    && account
                        .official_registration_id
                        .as_ref()
                        .is_none_or(|grant| {
                            id != &format!("{}{grant}", codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)
                        })
            })
            || (plan.oauth_only && !native_is_oauth_authorization_account(&account))
            || native_xai_base_denied(&collection, key, &plan, &account)
        {
            continue;
        }
        let Some(upstream) = native_operation_model(
            &collection,
            &plan,
            &account,
            request.auxiliary.as_deref(),
            request.image_input,
        ) else {
            continue;
        };
        if native_excluded(&collection.excluded_models, &upstream)
            || key.is_some_and(|key| native_excluded(&key.excluded_models, &upstream))
            || collection.account_model_rules.iter().any(|rule| {
                rule.account_id == account.id
                    && (native_excluded(&rule.excluded_models, &plan.model)
                        || native_excluded(&rule.excluded_models, &upstream))
            })
        {
            continue;
        }
        let Some(quota_wait) = native_model_quota_retry_wait(&collection, &account, &upstream)
        else {
            continue;
        };
        let official = native_is_chatgpt_plan_account(&account)
            && !account
                .id
                .starts_with(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX);
        candidates.push((account.id, upstream, quota_wait, official));
    }
    // Quota reservation checks must run outside the cooldown mutex.
    let states = host
        .cooldowns
        .lock()
        .map_err(|_| native_error(503, "service_unavailable", "Account state is unavailable"))?;
    let mut closest = None;
    for (account_id, upstream, quota_wait, official) in candidates {
        let (quota, soft) = if official {
            (None, None)
        } else {
            native_cooldown_waits(
                &states,
                &account_id,
                &upstream,
                collection.disable_cooling,
                Instant::now(),
            )
        };
        let wait = NativeRetryWait::new(quota.unwrap_or_default().max(quota_wait), soft.unwrap_or_default());
        closest = Some(closest.map_or(wait, |current: NativeRetryWait| current.earlier(wait)));
    }
    Ok(closest.and_then(|wait| wait.within(Duration::from_millis(collection.max_retry_interval_ms), max_wait)))
}

async fn native_image_retry_cooldown_wait(
    host: &NativeHostBridge,
    caller: &native_contract::Caller,
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    request: native_contract::RouteRequest,
    max_wait: Duration,
) -> Result<Option<Duration>, native_contract::ServiceError> {
    if collection.image_generation_mode == CodexLocalAccessImageGenerationMode::Disabled {
        return Ok(None);
    }
    let image_request = native_contract::ImageRouteRequest {
        model: Some(request.model),
        responses_model: None,
        edit: request.auxiliary.as_deref() == Some("images.edits"),
        target_account_id: request.target_account_id.clone(),
        force_refresh: false,
        preferred_account_id: request.preferred_account_id.clone(),
        excluded_account_ids: vec![],
    };
    let model = native_image_requested_model(collection, key, &image_request)?;
    let ids = if caller.id == NATIVE_INTERNAL_CALLER {
        request
            .target_account_id
            .filter(|id| internal_api_account_ids().contains(id))
            .into_iter()
            .collect()
    } else {
        if request.target_account_id.is_some() {
            return Err(native_error(
                403,
                "account_not_allowed",
                "Target account header is reserved for internal callers",
            ));
        }
        native_scoped_image_account_ids(collection, key, host.profile_dir.is_some())
    };
    let accounts = host
        .load_routing_accounts(
            ids,
            false,
        )
        .await?;
    let states = host
        .cooldowns
        .lock()
        .map_err(|_| native_error(503, "service_unavailable", "Account state is unavailable"))?;
    let mut closest = None;
    for account in accounts {
        if (caller.id != NATIVE_INTERNAL_CALLER
            && (service_account_paused(collection, &account.id) || account.frozen))
            || request.excluded_account_ids.contains(&account.id)
            || account.is_web_session_auth()
            || account.is_agent_identity_auth()
            || !codex_account::api_account_auth_allows_routing(&account)
            || request
                .preferred_account_id
                .as_ref()
                .is_some_and(|id| id != &account.id)
            || !native_quota_allows(collection, &account)
            || !native_image_source_allowed(collection, &account, &model)
            || !native_image_model_allowed(collection, key, &account, &model)
        {
            continue;
        }
        let Some(upstream) = native_image_source_model(collection, &account, &model) else {
            continue;
        };
        let (quota, soft) = native_cooldown_waits(
            &states,
            &account.id,
            &upstream,
            collection.disable_cooling,
            Instant::now(),
        );
        let wait = NativeRetryWait::new(quota.unwrap_or_default(), soft.unwrap_or_default());
        closest = Some(closest.map_or(wait, |current: NativeRetryWait| current.earlier(wait)));
    }
    Ok(closest.and_then(|wait| wait.within(Duration::from_millis(collection.max_retry_interval_ms), max_wait)))
}
