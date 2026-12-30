#[path = "codex_local_access_native_grok.rs"]
mod native_grok;
#[path = "codex_local_access_native_zcode.rs"]
mod native_zcode;
#[path = "codex_local_access_native_workbuddy.rs"]
mod native_workbuddy;

// Native provider selection, credentials and model catalogs. No legacy wire executor.

fn native_is_chatgpt_plan_account(account: &CodexAccount) -> bool {
    account.api_provider_id.as_deref() == Some("cockpit_chatgpt_plan")
}

fn native_is_oauth_authorization_account(account: &CodexAccount) -> bool {
    // SIWC is independently authorized OAuth even though its service-only
    // reference uses the API-key account shape. Ordinary provider keys stay out.
    !account.is_api_key_auth() || native_is_chatgpt_plan_account(account)
}

#[derive(Clone, Default)]
struct NativeRouteCodexCatalog {
    defaults: std::sync::OnceLock<Vec<String>>,
    routable: std::sync::OnceLock<Vec<String>>,
}

impl NativeRouteCodexCatalog {
    fn allows_codex_account(&self, model: &str) -> bool {
        // Third-party models in the client catalog do not prove that a
        // ChatGPT credential supports them.
        native_is_reserve_model(model)
            || self.defaults.get_or_init(default_codex_model_ids).iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(model.trim()))
            || (is_gpt_or_codex_namespace_model(model) && self.lists(model.trim()))
    }

    fn lists(&self, model: &str) -> bool {
        // Routable IDs read the saved wakeup presets. Share this snapshot
        // across all candidates and policy checks within the request.
        self.routable.get_or_init(|| {
            let mut models = api_service_routable_codex_model_ids();
            models.extend(api_service_supported_codex_model_ids());
            models
        }).iter().any(|candidate| candidate.eq_ignore_ascii_case(model))
    }
}

fn native_chatgpt_plan_model(
    catalog: &NativeRouteCodexCatalog,
    account: &CodexAccount,
    model: &str,
) -> Option<String> {
    if account.api_model_catalog.is_empty() {
        // Cold catalog is not absent consent. Retain the existing public/key
        // model ACL and only route locally known Codex models until GET /models
        // supplies this grant's real catalog; never expose arbitrary models.
        return catalog.allows_codex_account(model).then(|| model.trim().to_owned());
    }
    account
        .api_model_catalog
        .iter()
        .find(|candidate| candidate.trim().eq_ignore_ascii_case(model.trim()))
        .cloned()
}

#[derive(Clone)]
struct NativeModelRoutePlan {
    model: String,
    full_model: String,
    account_ids: Vec<String>,
    oauth_only: bool,
    provider: bool,
    automatic: bool,
    gateway: Option<CodexLocalAccessProviderGateway>,
    xai: bool,
    codex_catalog: NativeRouteCodexCatalog,
}

fn native_gateway_models(gateway: &CodexLocalAccessProviderGateway) -> Vec<String> {
    let mut models = gateway.upstream_models.clone();
    if !gateway.upstream_model.trim().is_empty() && !models.contains(&gateway.upstream_model) {
        models.push(gateway.upstream_model.clone());
    }
    models.retain(|model| !model.trim().is_empty());
    models
}

fn native_gateway_model(
    gateway: &CodexLocalAccessProviderGateway,
    model: &str,
    shells: bool,
) -> Result<String, native_contract::ServiceError> {
    let models = native_gateway_models(gateway);
    if model.is_empty() {
        return Ok(String::new());
    }
    if models.iter().any(|candidate| candidate == model) {
        return Ok(model.to_owned());
    }
    if shells
        && gateway.wire_api.as_deref() != Some("responses")
        && !crate::modules::codex_remote_service::is_known(&gateway.base_url, &gateway.api_key)
    {
        // A recognized remote Cockpit service advertises the model scope
        // granted to its key, so only its actual IDs are routable here.
        if let Some(slot) = provider_gateway_model_slots(&models)
            .into_iter()
            .find(|slot| slot.client_model == model)
        {
            return Ok(slot.upstream_model);
        }
    }
    Err(native_error(
        404,
        "model_not_found",
        "The selected provider route does not expose this model",
    ))
}

fn native_model_route_plan(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    model: &str,
) -> Result<NativeModelRoutePlan, native_contract::ServiceError> {
    if key.is_some_and(|key| is_antigravity_api_key_id(&key.id)) {
        return Err(native_error(403, "model_not_allowed", "This API key only supports Antigravity ACP routes"));
    }
    if key.is_some_and(|key| key.workbuddy_delegate.is_some()) {
        // A dedicated native actor owns its live ACP session. No generic
        // route, auxiliary endpoint, WebSocket or rebuild may reinterpret it
        // as a cloud text account or a member of another provider pool.
        return Err(native_error(
            400,
            "workbuddy_delegate_http_only",
            "This dedicated WorkBuddy key supports its HTTP Responses native-delegate profile only",
        ));
    }
    if model.starts_with(ANTIGRAVITY_ACP_PREFIX) {
        return Err(native_error(400, "antigravity_acp_responses_required",
            "Antigravity models use the native Responses tool bridge"));
    }
    let mut plan = NativeModelRoutePlan {
        model: model.into(),
        full_model: model.into(),
        account_ids: native_scoped_account_ids(collection, key),
        oauth_only: false,
        provider: false,
        automatic: key
            .is_none_or(|key| key.model_routing.is_none() && key.provider_gateway.is_none()),
        gateway: None,
        xai: false,
        codex_catalog: NativeRouteCodexCatalog::default(),
    };
    let Some(key) = key else {
        return Ok(plan);
    };
    if let Some(routing) = &key.model_routing {
        if !matches!(routing.failure_policy.as_str(), "" | "strict" | "fail") {
            return Err(native_error(
                400,
                "unsupported_route_policy",
                "Unknown model routing failure policy",
            ));
        }
        let selected = if let Some((namespace, model)) = model.split_once('/') {
            if model.is_empty() {
                return Err(native_error(
                    404,
                    "model_not_found",
                    "Provider model name is empty",
                ));
            }
            let route = routing
                .routes
                .iter()
                .find(|route| route.namespace == namespace)
                .ok_or_else(|| {
                    native_error(404, "model_route_not_found", "Unknown model namespace")
                })?;
            Some((route, model))
        } else if !matches!(routing.default_route.as_str(), "" | "oauth") {
            let route = routing
                .routes
                .iter()
                .find(|route| {
                    route.id == routing.default_route || route.namespace == routing.default_route
                })
                .ok_or_else(|| {
                    native_error(
                        400,
                        "model_route_not_found",
                        "The default model route does not exist",
                    )
                })?;
            Some((route, model))
        } else {
            None
        };
        if let Some((route, model)) = selected {
            if route.provider_account_id.trim().is_empty()
                || route
                    .native_provider
                    .as_deref()
                    .is_some_and(|provider| !matches!(provider, "" | "xai" | "zcode" | "workbuddy_acp"))
            {
                return Err(native_error(
                    400,
                    "invalid_provider_route",
                    "Provider route has no supported account binding",
                ));
            }
            plan.xai = route.native_provider.as_deref() == Some("xai");
            if !model.is_empty() {
                let base = if plan.xai {
                    native_api::grok_thinking::parse_model(model)?.0
                } else {
                    model.to_owned()
                };
                plan.model = native_gateway_model(&route.provider_gateway, &base, false)?;
            } else {
                plan.model.clear();
            }
            // The explicit route is its own grant. Never merge the default OAuth pool into it.
            plan.account_ids = vec![route.provider_account_id.clone()];
            plan.account_ids = active_service_account_ids(collection, plan.account_ids);
            plan.provider = true;
            plan.gateway = Some(route.provider_gateway.clone());
        } else {
            plan.oauth_only = true;
        }
    } else if let Some(gateway) = &key.provider_gateway {
        plan.model = match native_gateway_model(gateway, model, true) {
            Ok(model) => model,
            Err(_) if provider_gateway_allows_unlisted_model(key, gateway) => model.to_owned(),
            Err(error) => return Err(error),
        };
        plan.provider = true;
        plan.gateway = Some(gateway.clone());
    }
    Ok(plan)
}

fn native_plan_account_model(
    plan: &NativeModelRoutePlan,
    account: &CodexAccount,
) -> Option<String> {
    native_resolve_plan_account_model(plan, account)
}

fn native_resolve_plan_account_model(
    plan: &NativeModelRoutePlan,
    account: &CodexAccount,
) -> Option<String> {
    // Explicit provider routes do not broaden this grant's catalog. A cold
    // catalog uses only the pre-existing local Codex model allowlist.
    if native_is_chatgpt_plan_account(account) {
        let upstream = native_account_mapped_model(account, &plan.model).unwrap_or(&plan.model);
        return native_chatgpt_plan_model(&plan.codex_catalog, account, upstream);
    }
    if plan.provider {
        if crate::modules::codex_remote_service::is_known_account(account)
            && plan.gateway.as_ref().is_some_and(|gateway| {
                native_gateway_model(gateway, &plan.model, false).is_err()
            })
        {
            return None;
        }
        // An explicit provider catalog can contain additional models not yet in the account catalog.
        account.is_api_key_auth().then(|| plan.model.clone())
    } else {
        let model = if codex_account::is_grok_upstream_provider(account) {
            native_api::grok_thinking::parse_model(&plan.model).ok()?.0
        } else {
            plan.model.clone()
        };
        if plan.automatic {
            if !account.is_api_key_auth() {
                if let Some(upstream) = native_account_mapped_model(account, &model) {
                    return plan.codex_catalog.allows_codex_account(upstream).then(|| upstream.to_owned());
                }
            }
            if account.is_api_key_auth() || !account.api_model_catalog.is_empty() {
                let slots = automatic_api_service_account_model_slots(account);
                if !slots.is_empty() {
                    return slots
                        .into_iter()
                        .find(|(client, _)| client.trim().eq_ignore_ascii_case(model.trim()))
                        .map(|(_, upstream)| upstream);
                }
            }
            if !account.is_api_key_auth()
                && !codex_account::is_grok_upstream_provider(account)
                && !plan.codex_catalog.allows_codex_account(&model)
            {
                return None;
            }
            // Native/empty Responses pools accept the existing hidden routable models,
            // not names that are declared only by a different provider's route.
            let listed = native_is_reserve_model(&model) || plan.codex_catalog.lists(&model);
            if !listed {
                return None;
            }
        }
        native_account_model(account, &model)
    }
}

// A temporary provider test adds the tested model to its own catalog.
// It cannot grant the same model in the saved account's routing policy.
fn native_selected_catalog_missing(plan: &NativeModelRoutePlan, account: &CodexAccount) -> bool {
    account.is_api_key_auth()
        && !native_is_chatgpt_plan_account(account)
        && native_eligible(account)
        && plan.account_ids.contains(&account.id)
        && !automatic_api_service_account_model_slots(account).is_empty()
        && native_plan_account_model(plan, account).is_none()
}

fn native_plan_requires_account_mapping(plan: &NativeModelRoutePlan, accounts: &[CodexAccount]) -> bool {
    plan.oauth_only && !plan.codex_catalog.allows_codex_account(&plan.model)
        && accounts.iter().any(|account| {
            plan.account_ids.contains(&account.id)
                && native_is_oauth_authorization_account(account)
                && native_account_mapped_model(account, &plan.model).is_some()
        })
}

include!("codex_local_access_native_automatic.rs");

fn native_wire_api(
    account: &CodexAccount,
) -> Result<native_contract::WireApi, native_contract::ServiceError> {
    if native_is_chatgpt_plan_account(account)
        || !account.is_api_key_auth()
        || codex_account::is_grok_upstream_provider(account)
    {
        return Ok(native_contract::WireApi::Responses);
    }
    match account.api_wire_api.as_deref().unwrap_or("responses") {
        "responses" => Ok(native_contract::WireApi::Responses),
        "chat_completions" => Ok(native_contract::WireApi::Chat),
        "anthropic" => Ok(native_contract::WireApi::Anthropic),
        _ => Err(native_error(
            400,
            "unsupported_wire_api",
            "Unsupported provider protocol",
        )),
    }
}

fn native_account_owner(account: &CodexAccount, base_url: &str) -> String {
    if let Some(registration) = account.official_registration_id.as_deref() {
        // Preserve the existing grant owner namespace, never the source Codex
        // workspace owner. The logical account ID is recorded separately.
        let mut identity = account.clone();
        identity.official_registration_id = None;
        identity.id = format!(
            "{}{registration}",
            codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX
        );
        identity.user_id = None;
        identity.account_id = None;
        return native_account_owner(&identity, base_url);
    }
    // Managed OAuth refreshes keep a principal/workspace. An arbitrary API key
    // replacement has no such identity proof, even when the local record is the
    // same, so it must not reuse the old key's upstream continuation state.
    // Keep only a digest; credentials must never enter the identity database.
    let credential_scope = if codex_account::is_zcode_upstream_provider(account)
        || codex_account::is_workbuddy_upstream_provider(account)
    {
        format!(
            "{}:{}",
            account.api_credential_kind.as_deref().unwrap_or(""),
            account.api_credential_ref.as_deref().unwrap_or("")
        )
    } else if account.is_api_key_auth() && !codex_account::is_grok_upstream_provider(account) {
        format!(
            "{:x}",
            Sha256::digest(account.openai_api_key.as_deref().unwrap_or("").as_bytes())
        )
    } else {
        String::new()
    };
    let upstream_scope = if account.api_credential_ref.is_some() {
        format!(
            "{}:{}",
            account.upstream_grok_account_id.as_deref().unwrap_or(""),
            account.api_credential_ref.as_deref().unwrap_or("")
        )
    } else {
        account.upstream_grok_account_id.as_deref().unwrap_or("").to_string()
    };
    let agent_scope = account.agent_identity.as_ref().map(|identity| {
        (
            identity.agent_runtime_id.as_str(),
            identity.task_id.as_deref(),
            identity.account_id.as_str(),
            identity.chatgpt_user_id.as_str(),
        )
    });
    format!(
        "{}:{}:{}:{}:{}:{}:{}:{agent_scope:?}",
        account.id,
        if account.is_agent_identity_auth() {
            "agent"
        } else if account.is_api_key_auth() {
            "api"
        } else {
            "oauth"
        },
        account.user_id.as_deref().unwrap_or(""),
        account.account_id.as_deref().unwrap_or(""),
        upstream_scope,
        base_url.trim_end_matches('/'),
        credential_scope
    )
}

async fn native_account_credentials(
    account: CodexAccount,
    force: bool,
) -> Result<
    (CodexAccount, axum::http::HeaderMap, String, Option<String>),
    native_contract::ServiceError,
> {
    if account.is_web_session_auth() {
        return Err(native_error(
            403,
            "unsupported_account_kind",
            "Web session accounts only support quota inspection",
        ));
    }
    if native_is_chatgpt_plan_account(&account) {
        let registration_id = account
            .official_registration_id
            .as_deref()
            .or_else(|| account.id.strip_prefix("chatgpt_plan_"))
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                native_error(
                    401,
                    "chatgpt_plan_reauthorization_required",
                    "ChatGPT plan authorization has an invalid registration",
                )
            })?;
        // The independent credential store already moves local crypto/I/O to
        // blocking workers. Await its single-flight renewal without occupying
        // the shared Codex credential worker semaphore or a blocking thread.
        let (token, authorization_revision) = timeout(Duration::from_secs(60), async {
            if account.official_registration_id.is_some() {
                crate::modules::chatgpt_plan::inference_snapshot_for_source(
                    registration_id,
                    &account.id,
                    force,
                )
                .await
            } else {
                crate::modules::chatgpt_plan::inference_snapshot(registration_id, force).await
            }
        })
        .await
        .map_err(|_| native_credential_error("CHATGPT_PLAN_TIMEOUT"))?
        .map_err(|error| native_credential_error(&error))?;
        let mut headers = axum::http::HeaderMap::new();
        native_insert_bearer(&mut headers, &token)
            .map_err(|_| native_credential_error("CHATGPT_PLAN_REAUTH_REQUIRED"))?;
        return Ok((
            account,
            headers,
            "https://api.openai.com/v1".to_string(),
            Some(authorization_revision),
        ));
    }
    // Grok and agent identity can perform network work while building headers.
    let workers = if codex_account::is_grok_upstream_provider(&account) || account.is_agent_identity_auth() {
        &*NATIVE_RENEWAL_IO
    } else {
        &**NATIVE_ACCOUNT_IO
    };
    let permit = workers
        .acquire()
        .await
        .map_err(|_| {
            native_error(
                503,
                "service_unavailable",
                "Credential worker is unavailable",
            )
        })?;
    let runtime = tokio::runtime::Handle::current();
    let task = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        runtime.block_on(async move {
            let mut account = account;
            let mut headers = axum::http::HeaderMap::new();
            let base_url = if codex_account::is_grok_upstream_provider(&account) {
                let id = account.upstream_grok_account_id.as_deref().unwrap_or("");
                let current = crate::modules::grok_account::load_account(id)
                    .ok_or_else(|| "Grok account is unavailable".to_string())?;
                if current.is_cursor_session() {
                    return Err(crate::modules::grok_account::cursor_session_help());
                }
                if current.is_api_key_auth() {
                    return Err("Grok source must be an OAuth account".to_string());
                }
                let current = if force {
                    crate::modules::grok_account::force_refresh_account(id).await?;
                    crate::modules::grok_account::load_account(id)
                        .ok_or_else(|| "Grok account is unavailable".to_string())?
                } else if current.access_token.is_empty()
                    || current
                        .expires_at
                        .is_some_and(|expiry| expiry <= chrono::Utc::now().timestamp() + 30)
                {
                    crate::modules::grok_account::prepare_account_for_injection(id).await?
                } else {
                    current
                };
                headers = native_grok::credential_headers(
                    &current.access_token,
                    &native_grok::cached_client_version(),
                )?;
                native_grok::bind_owner(&mut account, &current);
                codex_account::GROK_CLI_CHAT_PROXY_BASE_URL.to_string()
            } else if account.is_agent_identity_auth() {
                let expected = if force {
                    account
                        .agent_identity
                        .as_ref()
                        .and_then(|identity| identity.task_id.as_deref())
                } else {
                    None
                };
                let (updated, auth, _) =
                    codex_agent_identity::build_authentication_headers_with_base_url(
                        &account,
                        expected,
                        codex_agent_identity::AGENT_IDENTITY_AUTH_API_BASE_URL,
                    )
                    .await?;
                account = updated;
                headers = auth;
                "https://chatgpt.com/backend-api/codex".to_string()
            } else if codex_account::is_zcode_upstream_provider(&account) {
                let source = crate::modules::zcode_account::load_account(
                    account.api_credential_ref.as_deref().unwrap_or(""),
                )
                .ok_or_else(|| "ZCode account is unavailable".to_string())?;
                let oauth = codex_account::is_zcode_oauth_upstream_provider(&account);
                if oauth != (source.auth_mode == crate::models::zcode::ZcodeAuthMode::Oauth) {
                    return Err("ZCode credential type changed; reconnect the account".to_string());
                }
                if oauth {
                    headers = native_zcode::oauth_credential_headers(&source)?;
                } else {
                    headers = native_zcode::credential_headers(&source)?;
                }
                native_zcode::bind_owner(&mut account, &source);
                native_zcode::base_url(&source).to_string()
            } else if account.is_api_key_auth() {
                if account.api_wire_api.as_deref() == Some("anthropic") && account.api_auth_scheme.as_deref() != Some("bearer") {
                    headers.insert("x-api-key", HeaderValue::from_str(account.openai_api_key.as_deref().unwrap_or("")).map_err(|_| "Invalid API key")?);
                } else { native_insert_bearer(
                    &mut headers,
                    account.openai_api_key.as_deref().unwrap_or(""),
                )?; }
                account
                    .api_base_url
                    .clone()
                    .filter(|url| !url.trim().is_empty())
                    .unwrap_or_else(|| "https://api.openai.com/v1".into())
            } else {
                native_insert_bearer(&mut headers, &account.tokens.access_token)?;
                "https://chatgpt.com/backend-api/codex".to_string()
            };
            if !account.is_api_key_auth() {
                if let Some(id) = account.account_id.as_deref().filter(|id| !id.is_empty()) {
                    headers.insert(
                        "chatgpt-account-id",
                        HeaderValue::from_str(id).map_err(|_| "Invalid account identity")?,
                    );
                }
                if account
                    .agent_identity
                    .as_ref()
                    .is_some_and(|identity| identity.chatgpt_account_is_fedramp)
                {
                    headers.insert("x-openai-fedramp", HeaderValue::from_static("true"));
                }
            }
            Ok::<_, String>((account, headers, base_url, None))
        })
    });
    timeout(Duration::from_secs(60), task)
        .await
        .map_err(|_| {
            native_error(
                504,
                "credential_refresh_timeout",
                "Credential preparation timed out",
            )
        })?
        .map_err(|_| native_error(500, "credential_refresh_failed", "Credential worker failed"))?
        .map_err(|error| native_credential_error(&error))
}

fn native_credential_error(error: &str) -> native_contract::ServiceError {
    match error {
        "WORKBUDDY_INVALID_REFERENCE" => native_error(
            400,
            "invalid_workbuddy_account",
            "WorkBuddy ACP requires a linked account with the native internal route",
        ),
        "ZCODE_OAUTH_REAUTH_REQUIRED" => native_error(
            401,
            "zcode_oauth_reauthorization_required",
            "ZCode OAuth credentials are unavailable; sign in again in ZCode",
        )
        .with_credential_scope(true),
        "ZCODE_START_PLAN_REQUIRED" => native_error(
            403, "zcode_start_plan_required",
            "Refresh your ZCode quota to confirm an active personal Z.ai Start Plan",
        ),
        "ZCODE_BIGMODEL_PROJECT_API_KEY_REQUIRED" => native_error(
            403,
            "zcode_bigmodel_project_api_key_required",
            "BigModel OAuth accounts require a project API key for inference; use a BigModel API Key account instead",
        ),
        "CHATGPT_PLAN_REAUTH_REQUIRED" | "CHATGPT_PLAN_DISCONNECTED" | "CHATGPT_PLAN_NOT_FOUND" => {
            native_error(
                401,
                "chatgpt_plan_reauthorization_required",
                "ChatGPT plan authorization is unavailable; sign in again",
            )
            .with_credential_scope(true)
        }
        "CHATGPT_PLAN_PERMISSION_REQUIRED" => native_error(
            403,
            "chatgpt_plan_permission_required",
            "ChatGPT plan usage permission is required",
        )
        .with_credential_scope(true),
        "CHATGPT_PLAN_NOT_VERIFIED" => native_error(
            403,
            "chatgpt_plan_verification_required",
            "Verify the ChatGPT plan authorization before using it in the API service",
        ),
        "CHATGPT_PLAN_TIMEOUT" => native_error(
            504,
            "chatgpt_plan_temporarily_unavailable",
            "ChatGPT plan credential renewal timed out; retry later",
        ),
        error if error.starts_with("CHATGPT_PLAN_") => native_error(
            503,
            "chatgpt_plan_temporarily_unavailable",
            "ChatGPT plan credentials are temporarily unavailable; retry later",
        ),
        "WORKBUDDY_MODEL_CATALOG_SCOPE_CHANGED" => native_error(
            409,
            "workbuddy_model_catalog_scope_changed",
            "WorkBuddy identity or enterprise changed; refresh model data before retrying",
        ),
        _ => native_error(
            401,
            "credentials_unavailable",
            "Unable to prepare account credentials; check authorization",
        ),
    }
}

fn native_insert_bearer(headers: &mut axum::http::HeaderMap, token: &str) -> Result<(), String> {
    if token.trim().is_empty() {
        return Err("Account token is empty".into());
    }
    let mut value =
        HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| "Invalid account token")?;
    value.set_sensitive(true);
    headers.insert(AUTHORIZATION, value);
    Ok(())
}

fn native_model_visible(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    plan: &NativeModelRoutePlan,
    account: &CodexAccount,
) -> bool {
    plan.account_ids.contains(&account.id)
        && native_eligible(account)
        && (!plan.oauth_only || native_is_oauth_authorization_account(account))
        && !native_xai_base_denied(collection, key, plan, account)
        && native_plan_account_model(plan, account).is_some_and(|upstream| {
            !native_excluded(&collection.excluded_models, &upstream)
                && !key.is_some_and(|key| native_excluded(&key.excluded_models, &upstream))
                && !collection.account_model_rules.iter().any(|rule| {
                    rule.account_id == account.id
                        && (native_excluded(&rule.excluded_models, &plan.model)
                            || native_excluded(&rule.excluded_models, &upstream))
                })
        })
}

// The disk catalog and /models must select the same route for capabilities.
fn native_catalog_model_account<'a>(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    plan: &NativeModelRoutePlan,
    accounts: &'a [CodexAccount],
) -> Option<&'a CodexAccount> {
    let requires_mapping = native_plan_requires_account_mapping(plan, accounts);
    plan.account_ids.iter().find_map(|id| accounts.iter().find(|account| {
        &account.id == id
            && (!requires_mapping || native_account_mapped_model(account, &plan.model).is_some())
            && (!plan.provider || account.official_registration_id.is_none())
            && (plan.provider
                || !accounts.iter().any(|other| {
                    other.id == account.id && other.official_registration_id.is_some()
                })
                || account.official_registration_id.is_some())
            && native_model_visible(collection, key, plan, account)
    }))
}

include!("codex_local_access_native_catalog_tools.rs");

fn native_catalog(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    accounts: &[CodexAccount],
) -> Result<Value, native_contract::ServiceError> {
    let mut candidates = Vec::new();
    let automatic =
        key.is_none_or(|key| key.provider_gateway.is_none() && key.model_routing.is_none());
    if let Some(gateway) = key.and_then(|key| key.provider_gateway.as_ref()) {
        let models = native_gateway_models(gateway);
        candidates.extend(models.iter().cloned());
        if gateway.wire_api.as_deref() != Some("responses")
            && !crate::modules::codex_remote_service::is_known(&gateway.base_url, &gateway.api_key)
        {
            candidates.extend(provider_gateway_model_slots(&models)
                .into_iter()
                .map(|slot| slot.client_model));
        }
    } else if automatic {
        let scope = native_scoped_account_ids(collection, key);
        let scoped = accounts
            .iter()
            .filter(|account| scope.contains(&account.id) && native_eligible(account))
            .cloned()
            .collect::<Vec<_>>();
        let mut fallback = api_service_supported_codex_model_ids();
        fallback.push(CODEX_GPT_RESERVE_MODEL_ID.into());
        candidates.extend(automatic_api_service_pool_model_ids(&scoped, fallback));
        // Server-provided plan models are already filtered for visibility.
        // Do not reduce them to the older Codex client's recommended set.
        for account in scoped
            .iter()
            .filter(|account| native_is_chatgpt_plan_account(account))
        {
            candidates.extend(account.api_model_catalog.iter().cloned());
        }
    } else {
        for account in accounts {
            if account.is_api_key_auth() {
                if key.is_some_and(|key| key.model_routing.is_some())
                    && !native_is_chatgpt_plan_account(account)
                {
                    continue;
                }
                candidates.extend(account.api_model_catalog.iter().cloned());
                if native_is_chatgpt_plan_account(account) && account.api_model_catalog.is_empty() {
                    candidates.extend(api_service_supported_codex_model_ids());
                }
                candidates.extend(
                    account
                        .api_model_mappings
                        .iter()
                        .map(|mapping| mapping.client_model.clone()),
                );
            } else {
                candidates.extend(codex_protocol::managed_codex_model_ids());
            }
        }
    }
    if !automatic && key.is_none_or(|key| key.provider_gateway.is_none()) {
        candidates.push("gpt-reserve".into());
    }
    if let Some(routing) = key.and_then(|key| key.model_routing.as_ref()) {
        for route in &routing.routes {
            candidates.extend(
                native_gateway_models(&route.provider_gateway)
                    .into_iter()
                    .map(|model| format!("{}/{model}", route.namespace)),
            );
        }
    }
    candidates.extend(
        collection
            .model_aliases
            .iter()
            .map(|alias| alias.alias.clone()),
    );
    let scoped_ids = native_scoped_account_ids(collection, key);
    candidates.extend(accounts.iter()
        .filter(|account| scoped_ids.contains(&account.id) && native_is_oauth_authorization_account(account))
        .flat_map(|account| &account.api_model_mappings)
        .map(|mapping| mapping.client_model.clone()));
    let mut ids = Vec::new();
    let mut selected = Vec::new();
    for candidate in candidates {
        let exposed = key
            .and_then(|key| key.model_prefix.as_deref())
            .filter(|prefix| !prefix.is_empty())
            .map(|prefix| format!("{}/{candidate}", prefix.trim_end_matches('/')))
            .unwrap_or(candidate);
        if ids.contains(&exposed) {
            continue;
        }
        let Ok(model) = native_model_for_key(collection, key, &exposed) else {
            continue;
        };
        let Ok(plan) = native_model_route_plan(collection, key, &model) else {
            continue;
        };
        if let Some(account) = native_catalog_model_account(collection, key, &plan, accounts) {
            ids.push(exposed.clone());
            selected.push((
                exposed,
                native_plan_account_model(&plan, account).unwrap_or_default(),
                account,
                plan,
            ));
        }
    }
    let mut value = codex_protocol::build_codex_client_models_response(&ids);
    if automatic {
        apply_profile_model_ordering(&mut value);
    }
    let remote_templates = native_catalog_remote_templates(accounts);
    if let Some(models) = value["models"].as_array_mut() {
        for model in models.iter_mut() {
            if let Some((exposed, upstream, account, plan)) = selected
                .iter()
                .find(|(id, _, _, _)| model["slug"].as_str() == Some(id.as_str()))
            {
                native_apply_catalog_tool_capabilities(
                    model, collection, key, plan, accounts, &remote_templates,
                );
                // A provider alias has already been resolved in the plan.
                if key.is_some_and(|key| key.provider_gateway.is_some())
                    && !exposed.eq_ignore_ascii_case(upstream)
                {
                    if let Some(fields) = model.as_object_mut() {
                        codex_protocol::apply_routed_gpt_instructions(fields, upstream);
                    }
                    apply_provider_upstream_context(model, upstream);
                }
                model["prefer_websockets"] = json!(native_catalog_prefers_websockets(
                    collection, key, plan, account
                ));
                if account.is_api_key_auth() {
                    let vision = native_catalog_vision(collection, plan, account, upstream);
                    apply_provider_catalog_image_input(model, vision);
                    if automatic {
                        let display = codex_account::provider_model_display_name(&plan.model);
                        if display.trim() != plan.model.trim() {
                            model["display_name"] = json!(display);
                        }
                        if let Some(template) = remote_templates.get(&(account.id.clone(),upstream.clone())).cloned().or_else(|| account_model_template(account, &plan.model))
                            .or_else(|| account_model_template(account, upstream))
                        {
                            for field in ["supported_reasoning_levels", "default_reasoning_level"] {
                                if let Some(value) = template.get(field) {
                                    model[field] = value.clone();
                                }
                            }
                        }
                    }
                }
                native_apply_oauth_mapping_metadata(model, account, &plan.model, upstream);
                if let Some(template) = remote_templates.get(&(account.id.clone(),upstream.clone()))
                {
                    let keep_recommended_priority = automatic
                        && model["slug"].as_str()
                            .and_then(crate::modules::codex_model_catalog::recommended_model_rank)
                            .is_some();
                    for field in REMOTE_MODEL_FIELDS {
                        if *field == "supports_search_tool"
                            || (keep_recommended_priority && *field == "priority")
                        {
                            continue;
                        }
                        if let Some(value) = template.get(*field) { model[*field] = value.clone(); }
                    }
                }
                native_apply_catalog_account_metadata(model, collection, account, &plan.model, upstream);
                native_restore_pool_inputs(model, collection, key, plan, accounts, &remote_templates);
            }
        }
        models.sort_by_key(|model| model["priority"].as_i64().unwrap_or(i64::MAX));
    }
    // The public and Codex client views must advertise the same image input
    // support after the selected route's aliases and metadata have been applied.
    let client_inputs: HashMap<_, _> = value["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| {
            let slug = model["slug"].as_str()?;
            let modalities = model["input_modalities"].as_array()?;
            Some((slug, modalities))
        })
        .collect();
    let public_models = selected
        .iter()
        .map(|(id, upstream, account, plan)| {
            let inputs = client_inputs.get(id.as_str());
            let vision = inputs.map(|modes| modes.iter().any(|value| value == "image"))
                .unwrap_or_else(|| native_catalog_vision(collection, plan, account, upstream));
            let mut entry = native_public_model_entry(
                account,
                id,
                upstream,
                remote_templates.get(&(account.id.clone(), upstream.clone())),
                vision,
            );
            if let Some(modes) = inputs {
                entry["model_info"]["input_modalities"] = json!(modes);
            }
            entry
        })
        .collect::<Vec<_>>();
    value["object"] = json!("list");
    value["data"] = json!(public_models);
    append_acp_pool_catalog(&mut value, collection, key);
    Ok(value)
}

async fn native_models(
    host: &NativeHostBridge,
    caller: &native_contract::Caller,
) -> Result<Value, native_contract::ServiceError> {
    let collection = host.collection().await?;
    let key = native_caller_key(&collection, caller)?;
    native_model_catalog_snapshot(host,caller,&collection,key).await.map(|(catalog,_)|catalog)
}

async fn native_model_catalog_snapshot(host:&NativeHostBridge, caller:&native_contract::Caller,
    collection:&CodexLocalAccessCollection,key:Option<&CodexLocalAccessApiKey>)
    ->Result<(Value,Vec<CodexAccount>),native_contract::ServiceError> {
    let mut ids = native_scoped_account_ids(collection, key);
    if let Some(routing) = key.and_then(|key| key.model_routing.as_ref()) {
        ids.extend(
            routing
                .routes
                .iter()
                .map(|route| route.provider_account_id.clone()),
        );
    }
    let scoped_image_ids = native_scoped_image_account_ids(
        collection,
        key,
        host.profile_dir.is_some(),
    );
    ids.extend(scoped_image_ids.iter().cloned());
    ids.sort();
    ids.dedup();
    let loaded = host.load_accounts(ids).await?;
    // Only image sources and explicitly mapped official accounts need the
    // unmodified versions. Apply restrictions to the same read for routing.
    let raw_accounts = if !collection.image_generation_account_ids.is_empty()
        || (key.is_some_and(|key| key.model_routing.is_some()) && !collection.official_account_bindings.is_empty()) {
        loaded.clone()
    } else {
        Vec::new()
    };
    let mut accounts = host.apply_routing_state(
        loaded,
        caller.id != NATIVE_INTERNAL_CALLER && key.is_none_or(|key| key.provider_gateway.is_none()),
    ).await?;
    if key.is_some_and(|key| key.model_routing.is_some()) {
        accounts.extend(
            raw_accounts
                .iter()
                .filter(|account| {
                    collection
                        .official_account_bindings
                        .contains_key(&account.id)
                })
                .cloned(),
        );
    }
    if !collection.antigravity_account_models.is_empty() || !collection.workbuddy_account_models.is_empty() {
        acp_windows::warm().await;
    }
    let mut catalog = native_catalog(&collection, key, &accounts)?;
    native_append_image_models(
        &mut catalog,
        &collection,
        key,
        if collection.image_generation_account_ids.is_empty() {
            &accounts
        } else {
            &raw_accounts
        },
        host.profile_dir.is_some(),
    );
    Ok((catalog,accounts))
}

// Some(ZERO) is ready now; Some(delay) is a known quota reset; None means
// quota policy cannot predict recovery. Reservation and entitlement denials
// must not be interpreted as promises that the account recovers at reset.
fn native_model_quota_retry_wait(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
    model: &str,
) -> Option<Duration> {
    if native_model_quota_allows(collection, account, model) {
        return Some(Duration::ZERO);
    }
    if (native_is_reserve_model(model) && !account.is_api_key_auth())
        || !native_bound_quota_reserve_allows(collection, account)
    {
        return None;
    }
    let now = now_ms();
    let snapshot = pool_account_quota_cooldown(collection, account, now)?;
    if !snapshot.active(now) {
        // The reset may have elapsed between the first policy check and now.
        return native_model_quota_allows(collection, account, model)
            .then_some(Duration::ZERO);
    }
    snapshot
        .reset_at_ms
        .map(|reset| Duration::from_millis(reset.saturating_sub(now).max(0) as u64))
}

fn native_pool_quota_floor_error(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
    model: &str,
) -> Option<native_contract::ServiceError> {
    if native_is_reserve_model(model) || native_is_chatgpt_plan_account(account) {
        return None;
    }
    let floors = configured_pool_quota_floors(collection, account)?;
    let now = now_ms();
    let cooldown = account_quota_cooldown_at_floors(account, now, floors)?;
    if !cooldown.active(now) {
        return None;
    }
    Some(pool_floor_error(floors, &cooldown, now))
}

fn pool_floor_error(
    floors: CodexLocalAccessQuotaFloors, cooldown: &AccountQuotaCooldown, now: i64,
) -> native_contract::ServiceError {
    native_error(429, "quota_reserved", "Account reached its configured minimum remaining quota")
        .with_retry_after(cooldown.reset_at_ms.map(|reset| Duration::from_millis(reset.saturating_sub(now) as u64)))
        .with_error_details(json!({
            "code": "quota_reserved",
            "message": "Account reached its configured minimum remaining quota",
            "minimumRemainingPercent": floors.hourly_percent.filter(|hourly| Some(*hourly) == floors.weekly_percent),
            "hourlyMinimumRemainingPercent": floors.hourly_percent,
            "weeklyMinimumRemainingPercent": floors.weekly_percent,
        }))
}

fn native_route_cooldown_waits(
    states: &HashMap<NativeCooldownKey, NativeCooldown>,
    account: &CodexAccount,
    model: &str,
    disable_cooling: bool,
    now: Instant,
) -> (Option<Duration>, Option<Duration>) {
    if native_is_chatgpt_plan_account(account)
        && !account.id.starts_with(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)
    {
        return (None, None);
    }
    native_cooldown_waits(states, &account.id, model, disable_cooling, now)
}

async fn native_select_route(
    host: &NativeHostBridge,
    caller: &native_contract::Caller,
    request: native_contract::RouteRequest,
) -> Result<native_contract::Route, native_contract::ServiceError> {
    native_select_route_with_owner_wait(host, caller, request, false).await
}

async fn native_select_route_with_owner_wait(
    host: &NativeHostBridge,
    caller: &native_contract::Caller,
    request: native_contract::RouteRequest,
    rebuild_available: bool,
) -> Result<native_contract::Route, native_contract::ServiceError> {
    let (mut route, commit) = native_select_candidate(host, caller, request, rebuild_available).await?;
    route.session_affinity = commit.await;
    Ok(route)
}

async fn native_select_candidate<'a>(
    host: &'a NativeHostBridge,
    caller: &native_contract::Caller,
    request: native_contract::RouteRequest,
    rebuild_available: bool,
) -> Result<(native_contract::Route, native_contract::RouteCommit<'a>), native_contract::ServiceError> {
    // Route preparation contains credential, proxy and installation futures.
    // Keep its state on the heap when nested inside an HTTP cooldown retry;
    // otherwise repeated polling/moves approach the default thread stack limit.
    let first = Box::pin(native_select_route_once(host, caller, request.clone(), rebuild_available)).await;
    let Err(error) = &first else {
        return first;
    };
    let max_wait = crate::modules::codex_native_api::contract::recoverable_route_cooldown_wait_limit(
        Duration::from_millis(host.collection().await?.max_retry_interval_ms),
    );
    let wait = error.owner_quota.as_ref().map_or(error.retry_after, |quota| quota.wait);
    if let Some(wait) = wait.filter(|wait| !wait.is_zero() && *wait <= max_wait) {
        if matches!(
            error.code,
            "no_available_account" | "account_cooling" | "usage_limit_reached"
        ) {
            tokio::time::sleep(wait).await;
            return Box::pin(native_select_route_once(host, caller, request, rebuild_available)).await;
        }
    }
    first
}

async fn native_select_route_once<'a>(
    host: &'a NativeHostBridge,
    caller: &native_contract::Caller,
    mut request: native_contract::RouteRequest,
    rebuild_available: bool,
) -> Result<(native_contract::Route, native_contract::RouteCommit<'a>), native_contract::ServiceError> {
    let mut collection = host.routing_collection().await?;
    if caller.id == NATIVE_INTERNAL_CALLER {
        collection.account_quota_floors.clear();
        collection.account_speeds.clear();
    }
    let key = native_caller_key(&collection, caller)?;
    let public_model = native_model_for_key(&collection, key, &request.model)?;
    let plan = native_model_route_plan(&collection, key, &public_model)?;
    // A continuation pins the credential namespace, never an account's currently
    // selected mode. Only the current explicit binding can translate that pin.
    if let Some(grant) = request
        .preferred_account_id
        .as_deref()
        .and_then(|id| id.strip_prefix(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX))
    {
        if !plan
            .account_ids
            .iter()
            .any(|id| Some(id) == request.preferred_account_id.as_ref())
        {
            let matches = collection
                .official_account_bindings
                .iter()
                .filter(|(source, id)| id.as_str() == grant && plan.account_ids.contains(source))
                .collect::<Vec<_>>();
            if caller.id == NATIVE_INTERNAL_CALLER || matches.len() != 1 {
                return Err(native_error(
                    409,
                    "account_binding_unavailable",
                    "The original authorization is no longer selected",
                ));
            }
            let (source, _) = matches[0];
            let association_valid = if !plan.provider
                && native_official_fallback_operation(host, caller, &request)
            {
                // A paused/expired official credential does not revoke the
                // independently valid source association. Mapping still owns
                // the mandatory safe-history rebuild before using local OAuth.
                crate::modules::chatgpt_plan::official_route_snapshot(grant, source, &plan.model)
                    .await
                    .map(|_| ())
            } else {
                crate::modules::chatgpt_plan::validate_source_binding(grant, source)
                    .await
                    .map(|_| ())
            };
            association_valid.map_err(|_| {
                native_error(
                    409,
                    "account_binding_unavailable",
                    "The original authorization binding is unavailable",
                )
            })?;
            request.preferred_account_id = Some(source.clone());
        }
    }
    if caller.id != NATIVE_INTERNAL_CALLER
        && request
            .preferred_account_id
            .as_deref()
            .is_some_and(|id| service_account_paused(&collection, id))
    {
        return Err(native_error(
            503,
            "service_member_paused",
            "This API service member is paused",
        ));
    }
    let model = plan.model.clone();
    let ids = if caller.id == NATIVE_INTERNAL_CALLER {
        let target = request.target_account_id.as_ref().ok_or_else(|| {
            native_error(
                400,
                "missing_account",
                "Internal request requires a target account",
            )
        })?;
        if !internal_api_account_ids().contains(target) {
            return Err(native_error(
                403,
                "account_not_allowed",
                "Target account is not registered",
            ));
        }
        vec![target.clone()]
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
    let _selection_guard = native_acquire_selection_guard(
        host,
        caller,
        &request,
        native_selection_wait_budget(
            &collection,
            native_api::execution::remaining_prepare_budget(),
        ),
    )
    .await?;
    let mut accounts = host
        .load_routing_accounts(ids, caller.id != NATIVE_INTERNAL_CALLER && !plan.provider)
        .await?;
    let scope_fingerprint = native_official_scope_fingerprint(&collection, caller);
    let mut local_fallbacks = native_official_preflight_fallbacks(
        host,
        caller,
        &collection,
        key,
        &plan,
        &request,
        &mut accounts,
    )
    .await;
    if request
        .auxiliary
        .as_deref()
        .is_some_and(|operation| operation != "responses.websocket")
        && !accounts.is_empty()
        && accounts.iter().all(native_is_chatgpt_plan_account)
    {
        return Err(native_chatgpt_plan_auxiliary_error(
            request
                .auxiliary
                .as_deref()
                .expect("auxiliary operation checked"),
        ));
    }
    if native_api::execution::has_thread_choice() && plan.automatic && !plan.provider
        && request.auxiliary.as_deref().is_none_or(|op| op == "responses.websocket")
        && accounts.iter().any(|account| {
            request.preferred_account_id.as_deref() == Some(account.id.as_str())
                && native_selected_catalog_missing(&plan, account)
        })
    {
        let message = crate::modules::i18n::translate(
            &crate::modules::config::get_user_config().language,
            "common.codexUsage.choiceCatalogMissing", &[],
        );
        return Err(native_error(409, "thread_account_unavailable", &message)
            .with_upstream_not_sent(true));
    }
    let requires_mapping = native_plan_requires_account_mapping(&plan, &accounts);
    accounts.retain(|account| {
        native_eligible(account)
            && (!requires_mapping || native_account_mapped_model(account, &plan.model).is_some())
            && native_auxiliary_eligible(account, request.auxiliary.as_deref())
            && !request.excluded_account_ids.contains(&account.id)
            && !account.official_registration_id.as_ref().is_some_and(|id| {
                request.excluded_account_ids.contains(&format!(
                    "{}{id}",
                    codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX
                ))
            })
            && (!plan.oauth_only || native_is_oauth_authorization_account(account))
            && !native_xai_base_denied(&collection, key, &plan, account)
            && native_operation_model(
                &collection,
                &plan,
                account,
                request.auxiliary.as_deref(),
                request.image_input,
            )
            .is_some_and(|upstream| {
                !native_excluded(&collection.excluded_models, &upstream)
                    && !key.is_some_and(|key| native_excluded(&key.excluded_models, &upstream))
                    && !collection.account_model_rules.iter().any(|rule| {
                        rule.account_id == account.id
                            && (native_excluded(&rule.excluded_models, &model)
                                || native_excluded(&rule.excluded_models, &plan.model)
                                || native_excluded(&rule.excluded_models, &upstream))
                    })
            })
    });
    native_filter_capability_backups(&collection, &plan, &request, &mut accounts)?;
    // A continuation bound to a specific credential cannot move to another account.
    if request.image_input && plan.automatic && request.preferred_account_id.is_none()
        && accounts.iter().any(|account| native_official_vision(&plan, account))
    {
        // Do not strip attachments on a text-only relay when this request
        // can use the same official image-capable route advertised above.
        accounts.retain(|account| {
            !account.is_api_key_auth() || native_plan_account_model(&plan, account)
                .is_none_or(|id| native_account_vision_capability(account, &id) != Some(false)
                    || native_catalog_vision(&collection, &plan, account, &id))
        });
    }
    let had_compatible_candidates = !accounts.is_empty();
    // Quota reservation uses a separate coordinator lock. Resolve quota readiness
    // first, then combine it with in-memory cooldowns without nesting those locks.
    let mut reserved_owner_error = None;
    let mut pool_quota_floor_error = None;
    let mut bound_quota_reserve_error = None;
    let quota_candidates: HashMap<_, _> = accounts
        .iter()
        .filter_map(|account| {
            let upstream = native_operation_model(
                &collection,
                &plan,
                account,
                request.auxiliary.as_deref(),
                request.image_input,
            )?;
            let mut is_quota_reserved = false;
            if let Some(error) = native_pool_quota_floor_error(&collection, account, &upstream) {
                is_quota_reserved = true;
                if request.preferred_account_id.as_ref() == Some(&account.id) {
                    reserved_owner_error = Some(error.with_local_rejected_account(account.id.clone()));
                    return None;
                }
                pool_quota_floor_error.get_or_insert(error);
            }
            let wait = native_model_quota_retry_wait(&collection, account, &upstream);
            if wait.is_none()
                && !native_is_chatgpt_plan_account(account)
                && (!native_is_reserve_model(&upstream)
                    || account.is_api_key_auth()
                    || account_has_gpt_reserve_entitlement(account))
            {
                let reserve_error = quota_reserve_policy(&collection, &account.id)
                    .and_then(|reserve| {
                        let runtime = quota_reserve_coordinator().lock().ok()?;
                        quota_reserve_admission_error(&reserve, account, runtime.accounts.get(&account.id))
                    });
                if let Some(error) = reserve_error {
                    is_quota_reserved = true;
                    if request.preferred_account_id.as_ref() == Some(&account.id) {
                        reserved_owner_error = Some(error.with_local_rejected_account(account.id.clone()));
                    } else {
                        bound_quota_reserve_error.get_or_insert(error);
                    }
                }
            }
            // Keep the mapped model even when a quota reset time is unknown.
            let snapshot = native_included_quota_exhaustion(&collection, account, &upstream, now_ms());
            Some((account.id.clone(), (upstream, wait, is_quota_reserved, snapshot)))
        })
        .collect();
    // An eligible continuation owner can be temporarily protected by the local
    // reserve. Let the request layer check whether its history can be rebuilt.
    if let Some(error) = reserved_owner_error {
        return Err(error);
    }
    let mut closest_cooldown = None;
    let mut all_candidates_usage_exhausted = !accounts.is_empty();
    let mut any_candidate_usage_exhausted = false;
    let mut owner_usage_exhausted = false;
    let mut owner_reset_at = None;
    let mut earliest_quota_reset = None;
    let mut all_candidates_quota_reserved = !accounts.is_empty();
    let mut soft_candidates = Vec::new();
    let confirmed_quota_failover;
    {
        let cooldowns = host.cooldowns.lock().map_err(|_| {
            native_error(503, "service_unavailable", "Account state is unavailable")
        })?;
        let now = Instant::now();
        let now_ms = now_ms();
        confirmed_quota_failover = request.excluded_account_ids.iter().any(|id| {
            native_confirmed_quota_active(&cooldowns, id, &model, now)
        });
        accounts = accounts.into_iter().filter_map(|account| {
            let Some((upstream, quota_wait, is_quota_reserved, snapshot_quota)) = quota_candidates.get(&account.id) else {
                all_candidates_usage_exhausted = false;
                all_candidates_quota_reserved = false;
                return None;
            };
            let snapshot_exhausted = snapshot_quota.as_ref().is_some_and(|quota| quota.active(now_ms));
            let confirmed_exhausted = native_confirmed_quota_active(&cooldowns, &account.id, upstream, now);
            let exhausted = snapshot_exhausted || confirmed_exhausted;
            if request.preferred_account_id.as_ref() == Some(&account.id) {
                owner_usage_exhausted = exhausted;
            }
            all_candidates_usage_exhausted &= exhausted;
            any_candidate_usage_exhausted |= exhausted;
            all_candidates_quota_reserved &= *is_quota_reserved;
            let quota_wait = (*quota_wait)?;
            let (memory_quota, soft_wait) = native_route_cooldown_waits(
                &cooldowns, &account, upstream, collection.disable_cooling, now,
            );
            let is_owner = request.preferred_account_id.as_ref() == Some(&account.id);
            let hard_wait = quota_wait.max(memory_quota.unwrap_or_default());
            // A scheduler backoff can outlive the known window. It does not
            // tell the client when the upstream quota actually resets.
            if snapshot_exhausted && memory_quota.is_none() {
                let reset = snapshot_quota.as_ref().and_then(|quota| quota.reset_at_ms);
                if is_owner {
                    owner_reset_at = reset;
                }
                if let Some(at) = reset {
                    earliest_quota_reset = Some(earliest_quota_reset.map_or(at, |old: i64| old.min(at)));
                }
            }
            if !hard_wait.is_zero()
                && (is_owner || request.preferred_account_id.is_none())
            {
                closest_cooldown =
                    Some(closest_cooldown.map_or(hard_wait, |current: Duration| current.min(hard_wait)));
            }
            if *is_quota_reserved || exhausted || !hard_wait.is_zero() {
                return None;
            }
            if let Some(wait) = soft_wait.filter(|_| !is_owner) {
                soft_candidates.push((wait, account));
                return None;
            }
            Some(account)
        }).collect();
    }
    // Without a verified rebuild, an exhausted owner is a usage limit rather
    // than a temporary service outage. An unknown reset remains unknown; a
    // verified rebuild still follows the existing account-switch path below.
    if !rebuild_available && owner_usage_exhausted {
        return Err(native_owner_usage_exhausted_error(
            closest_cooldown,
            owner_reset_at,
            !accounts.is_empty(),
        ));
    }
    // A known continuation owner can be temporarily cooling even while another
    // account is ready. Keep its ownership pin, but expose a retryable failure
    // instead of treating that temporary absence as a broken binding.
    if let Some(wait) = closest_cooldown.filter(|_| request.preferred_account_id.is_some()) {
        return Err(native_account_cooling_error(
            wait,
            collection.max_retry_interval_ms,
            rebuild_available && !accounts.is_empty(),
        ));
    }
    let mut soft_fallback = accounts.is_empty()
        && request.preferred_account_id.is_none()
        && !soft_candidates.is_empty();
    if soft_fallback {
        soft_candidates.sort_by_key(|(wait, _)| *wait);
        accounts.extend(soft_candidates.drain(..).map(|(_, account)| account));
    }
    if accounts.is_empty() {
        if all_candidates_usage_exhausted
            && request.preferred_account_id.is_none()
            && request.capability_fallback_from.is_none()
        {
            if let Some(error) = pool_quota_floor_error {
                return Err(terminal_pool_floor(error, earliest_quota_reset));
            }
            return Err(native_usage_exhausted_error(closest_cooldown));
        }
        if all_candidates_quota_reserved
            && request.preferred_account_id.is_none()
            && request.capability_fallback_from.is_none()
        {
            if let Some(error) = bound_quota_reserve_error.or(pool_quota_floor_error) {
                return Err(terminal_pool_floor(error, earliest_quota_reset));
            }
        }
        if request.capability_fallback_from.is_some() {
            return Err(native_error(
                503,
                "capability_fallback_no_compatible_account",
                "No compatible account is available within this API key's model scope",
            )
            .with_retry_after(closest_cooldown));
        }
        return Err(native_no_available_account_error(
            had_compatible_candidates,
            closest_cooldown,
            any_candidate_usage_exhausted,
            collection.max_retry_interval_ms,
        ));
    }
    let routing_namespace = native_routing_namespace(
        caller,
        &request.model,
        &plan.account_ids,
        request.target_account_id.as_deref(),
    );
    let route_instant = chrono::Utc::now();
    let route_now_secs = route_instant.timestamp();
    let route_now_ms = route_instant.timestamp_millis();
    let effective_quotas = snapshot_effective_account_quotas_with_filter(
        &accounts,
        |account| {
            quota_candidates
                .get(&account.id)
                .is_some_and(|(upstream, ..)| native_is_ordinary_quota_model(upstream))
        },
        route_now_secs,
        route_now_ms,
    );
    if !soft_fallback {
        native_sort_accounts_scoped_with_quotas(
            host,
            &mut accounts,
            &collection,
            key,
            &routing_namespace,
            &effective_quotas,
            route_now_secs,
            route_now_ms,
        );
    }
    let search = request.auxiliary.as_deref() == Some("search");
    let relay_flags: HashMap<String, bool> = if search || plan.automatic {
        accounts
            .iter()
            .map(|account| {
                (
                    account.id.clone(),
                    native_account_relay_flag(account, &collection, search, plan.automatic),
                )
            })
            .collect()
    } else {
        HashMap::new()
    };
    if !soft_fallback && (search || plan.automatic) {
        // Prefer the native transport within each configured account priority.
        accounts.sort_by_cached_key(|account| {
            let priority = account_usage_priority(native_account_routing_rule(account, &collection));
            let relay = relay_flags.get(&account.id).copied().unwrap_or(false);
            (std::cmp::Reverse(priority), relay)
        });
    }
    let mut audio_deferred = HashSet::new();
    if !soft_fallback && !plan.provider && request.model == "gpt-6.3-astra"
        && request.preferred_account_id.is_none() && request.target_account_id.is_none()
        && request.soft_preferred_account_id.is_none()
        && request.auxiliary.is_none()
        && request.required_capabilities.iter().any(|id| id == "audio_input")
        && collection.routing_strategy == CodexLocalAccessRoutingStrategy::Auto
        && !native_api::execution::has_thread_choice()
    {
        audio_deferred = host.audio_hints.lock().ok()
            .map(|mut hints| hints.for_caller(&caller.id, Instant::now()))
            .unwrap_or_default();
        if !audio_deferred.is_empty() {
            native_order_astra_audio(&mut accounts, &collection, key, &audio_deferred, |account| {
                quota_candidates.get(&account.id).is_some_and(|(model, ..)| model == "gpt-6.3-astra")
            });
        }
    }
    if !soft_fallback && request.capability_fallback_from.is_some() {
        accounts.sort_by_key(|account| {
            collection
                .capability_fallback
                .account_ids
                .iter()
                .position(|id| id == &account.id)
                .unwrap_or(usize::MAX)
        });
    }
    if host.collection_override.is_some() {
        native_contract::Host::set_session_affinity_enabled(host, collection.session_affinity);
    }
    let (local_ids, parent_id) = native_soft_binding_ids(
        request.session_id.as_deref(),
        request.thread_id.as_deref(),
        request.parent_thread_id.as_deref(),
    );
    let binding_keys: Vec<String> = if collection.session_affinity {
        local_ids
            .into_iter()
            .map(|id| native_soft_binding_key(&caller.id, &request.model, id))
            .collect()
    } else {
        vec![]
    };
    let parent_key = collection
        .session_affinity
        .then(|| parent_id.map(|id| native_soft_binding_key(&caller.id, &request.model, id)))
        .flatten();
    let can_balance_pool = collection.session_affinity
        && request.preferred_account_id.is_none()
        && request.target_account_id.is_none()
        && request.capability_fallback_from.is_none()
        && !soft_fallback
        && !native_api::execution::has_thread_choice()
        && collection.routing_strategy != CodexLocalAccessRoutingStrategy::SingleAccount
        && accounts.len() > 1;
    let can_spread_child_strategy = matches!(
        collection.routing_strategy,
        CodexLocalAccessRoutingStrategy::QuotaHighFirst | CodexLocalAccessRoutingStrategy::Auto
    );
    let leading_priority =
        account_usage_priority(native_account_routing_rule(&accounts[0], &collection));
    let account_affinity_reusable = |id: &str| {
        !soft_fallback
            && !confirmed_quota_failover
            && accounts.iter().any(|account| {
                account.id == id
                    && account_usage_priority(native_account_routing_rule(account, &collection))
                        == leading_priority
            })
    };
    let (
        binding_epoch,
        affinity_enabled,
        binding_snapshot,
        local_preferred,
        parent_preferred,
        active_counts,
    ) = {
        let mut bindings = host.bindings.lock().await;
        let binding_epoch = host.binding_epoch.load(Ordering::Acquire);
        let affinity_enabled = host.session_affinity_enabled.load(Ordering::Acquire);
        bindings.prune(
            binding_epoch,
            affinity_enabled,
            collection.session_affinity_ttl_ms.max(60_000),
        );
        let binding_snapshot: Vec<Option<uuid::Uuid>> = binding_keys
            .iter()
            .map(|key| bindings.entries.get(key.as_str()).map(|entry| entry.id))
            .collect();
        // Verify local binding is actually reusable in the current leading tier;
        // otherwise fall through to parent affinity or cold-session balancing.
        let local_preferred = if request.preferred_account_id.is_none() {
            binding_keys
                .iter()
                .find_map(|key| bindings.entries.get(key.as_str()).map(|e| e.account.clone()))
                .filter(|id| account_affinity_reusable(id))
        } else {
            None
        };
        let parent_preferred =
            if request.preferred_account_id.is_none() && local_preferred.is_none() {
                parent_key
                    .as_ref()
                    .and_then(|key| bindings.entries.get(key.as_str()).map(|e| e.account.clone()))
                    .filter(|id| account_affinity_reusable(id))
            } else {
                None
            };
        let need_active_counts = can_balance_pool
            && affinity_enabled
            && local_preferred.is_none()
            && (collection.routing_strategy == CodexLocalAccessRoutingStrategy::QuotaHighFirst
                || (can_spread_child_strategy && parent_preferred.is_some()));
        let active_counts = if need_active_counts {
            let candidate_ids: HashSet<&str> =
                accounts.iter().map(|account| account.id.as_str()).collect();
            bindings.active_session_counts(
                route_now_ms,
                NATIVE_ACTIVE_SESSION_BALANCE_WINDOW_MS,
                Some(&candidate_ids),
            )
        } else {
            HashMap::new()
        };
        (
            binding_epoch,
            affinity_enabled,
            binding_snapshot,
            local_preferred,
            parent_preferred,
            active_counts,
        )
    };
    let can_balance = can_balance_pool && affinity_enabled;
    let has_capacity = if can_balance
        && local_preferred.is_none()
        && (collection.routing_strategy == CodexLocalAccessRoutingStrategy::QuotaHighFirst
            || (can_spread_child_strategy && parent_preferred.is_some()))
    {
        Some(native_accounts_with_capacity(host, &collection, &accounts))
    } else {
        None
    };
    let child_spread_peers = if can_balance
        && !confirmed_quota_failover
        && can_spread_child_strategy
        && request.requires_permit
    {
        parent_preferred
            .as_deref()
            .zip(has_capacity.as_ref())
            .map(|(parent_id, capacity)| {
                native_child_spread_eligible_ids(
                    parent_id,
                    &accounts,
                    &collection,
                    key,
                    &effective_quotas,
                    capacity,
                    &relay_flags,
                    &audio_deferred,
                    route_now_ms,
                )
            })
            .filter(|peers| !peers.is_empty())
    } else {
        None
    };
    let spread_parent = child_spread_peers
        .as_ref()
        .and_then(|_| parent_preferred.as_deref());
    let from_parent = request.preferred_account_id.is_none()
        && local_preferred.is_none()
        && parent_preferred.is_some()
        && spread_parent.is_none();
    let preferred = request
        .preferred_account_id
        .clone()
        .or(local_preferred)
        .or_else(|| {
            if spread_parent.is_none() {
                parent_preferred.clone()
            } else {
                None
            }
        });
    if let Some(preferred) = preferred.as_ref() {
        if let Some(position) = accounts.iter().position(|account| &account.id == preferred) {
            // A hard opaque/recovery pin overrides scheduling. A soft cached
            // account does not bypass the preferred/regular/backup tier policy.
            if request.preferred_account_id.is_some()
                || (!soft_fallback
                    && account_usage_priority(native_account_routing_rule(&accounts[position], &collection))
                        == leading_priority)
            {
                accounts.swap(0, position);
            }
        } else if request.preferred_account_id.is_some() {
            return Err(native_binding_unavailable_error(closest_cooldown));
        }
    }
    let soft_affinity_selected = !soft_fallback
        && !confirmed_quota_failover
        && preferred
            .as_ref()
            .is_some_and(|id| accounts.first().is_some_and(|account| &account.id == id));
    if let (Some(parent_id), Some(eligible_ids)) = (spread_parent, child_spread_peers.as_ref()) {
        // Restrict single-concurrency child spread strictly to eligible same-tier
        // peers first, falling back directly to parent (preserving Parent source)
        // before any other pool member.
        native_child_spread_reorder(
            &mut accounts,
            parent_id,
            eligible_ids,
            &collection,
            &effective_quotas,
            &active_counts,
        );
    } else if can_balance
        && !soft_affinity_selected
        && collection.routing_strategy == CodexLocalAccessRoutingStrategy::QuotaHighFirst
    {
        if let Some(capacity) = has_capacity.as_ref() {
            native_balance_cold_quota_high_first(
                &mut accounts,
                &collection,
                key,
                &effective_quotas,
                &active_counts,
                capacity,
                &relay_flags,
            );
        }
    }
    let has_ready_backups = accounts.len() > 1;
    if request.preferred_account_id.is_some() {
        accounts.truncate(1);
    }
    let admission_deadline = Instant::now() + native_account_concurrency_wait(&collection);
    let mut admission_settings = None;
    let mut use_affinity = soft_affinity_selected;
    let (account, upstream_model, permit) = loop {
        let settings = admission_settings.as_ref().unwrap_or(&collection);
        let (position, permit, queued) = if use_affinity && accounts.len() > 1 {
            let (position, permit) = Box::pin(native_acquire_affinity_permit(
                host,
                settings,
                &accounts,
                request.requires_permit,
            ))
            .await?;
            (position, permit, false)
        } else {
            Box::pin(native_acquire_account_permit_impl(
                host, settings, &accounts, request.requires_permit,
            )).await?
        };
        let account = &accounts[position];
        let upstream_model = native_operation_model(
            &collection,
            &plan,
            account,
            request.auxiliary.as_deref(),
            request.image_input,
        )
        .ok_or_else(|| native_error(403, "model_not_allowed", "Selected model is unavailable"))?;
        // A regular quota refresh can publish new evidence without an upstream
        // failure on this host. Only re-read the selected OAuth account after a queue wait.
        let queued_owner_quota = if queued
            && request.preferred_account_id.as_deref() == Some(account.id.as_str())
            && !account.is_api_key_auth()
            && !native_is_chatgpt_plan_account(account)
            && !native_is_reserve_model(&upstream_model)
        {
            let budget = native_selection_wait_budget(
                &collection, native_api::execution::remaining_prepare_budget(),
            );
            let refreshed = timeout(budget, host.load_accounts(vec![account.id.clone()]))
                .await
                .map_err(|_| native_error(504, "account_read_timeout", "Account quota refresh check timed out"))??
                .pop();
            if let Some(error) = refreshed.as_ref().and_then(|account| {
                native_pool_quota_floor_error(&collection, account, &upstream_model)
            }) {
                return Err(error.with_local_rejected_account(account.id.clone()));
            }
            refreshed.as_ref().and_then(|account| {
                native_included_quota_exhaustion(&collection, account, &upstream_model, now_ms())
            })
        } else {
            None
        };
        // Another request can cool this account while its semaphore is queued.
        // Recheck the mapped model after admission, without holding the state
        // lock across a wait or charging an upstream attempt for a local skip.
        let (quota_wait, defer_soft_wait, recovered, confirmed_quota) = {
            let states = host.cooldowns.lock().map_err(|_| {
                native_error(503, "service_unavailable", "Account state is unavailable")
            })?;
            let now = Instant::now();
            let (quota, soft) = native_route_cooldown_waits(
                &states, account, &upstream_model, collection.disable_cooling, now,
            );
            let confirmed = native_confirmed_quota_active(&states, &account.id, &upstream_model, now);
            if quota.is_none() && soft.is_some() && !soft_fallback
                && request.preferred_account_id.is_none()
            {
                let healthy = |candidate: &CodexAccount| {
                    candidate.id != account.id
                        && quota_candidates.get(&candidate.id).is_some_and(|(model, ..)| {
                            native_route_cooldown_waits(
                                &states, candidate, model, collection.disable_cooling, now,
                            ) == (None, None)
                        })
                };
                if accounts.iter().any(healthy) {
                    (quota, soft, None, confirmed)
                } else {
                    let recovered = soft_candidates.iter().position(|(_, candidate)| healthy(candidate));
                    (quota, soft.filter(|_| recovered.is_some()), recovered, confirmed)
                }
            } else {
                (quota, None, None, confirmed)
            }
        };
        let now_ms = now_ms();
        if let Some(snapshot) = queued_owner_quota.filter(|snapshot| snapshot.active(now_ms)) {
            let snapshot_wait = snapshot.reset_at_ms.map(|reset| {
                Duration::from_millis(reset.saturating_sub(now_ms) as u64)
            });
            let wait = snapshot_wait.max(quota_wait);
            if !rebuild_available {
                let reset_at = snapshot.reset_at_ms.filter(|_| quota_wait.is_none());
                return Err(native_owner_usage_exhausted_error(
                    wait,
                    reset_at,
                    has_ready_backups,
                ));
            }
            if let Some(wait) = wait {
                return Err(native_account_cooling_error(
                    wait, collection.max_retry_interval_ms, has_ready_backups,
                ));
            }
            return Err(native_binding_unavailable_error(None));
        }
        let Some(wait) = quota_wait.or(defer_soft_wait) else {
            break (accounts.swap_remove(position), upstream_model, permit);
        };
        drop(permit);
        let rejected = accounts.remove(position);
        if let Some(index) = recovered {
            accounts.insert(0, soft_candidates.swap_remove(index).1);
        }
        if quota_wait.is_none() {
            soft_candidates.push((wait, rejected));
        } else {
            closest_cooldown = Some(closest_cooldown.map_or(wait, |current| current.min(wait)));
        }
        if request.preferred_account_id.is_some() {
            if !rebuild_available && confirmed_quota {
                return Err(native_owner_usage_exhausted_error(
                    Some(wait),
                    None,
                    has_ready_backups,
                ));
            }
            return Err(native_account_cooling_error(
                wait,
                collection.max_retry_interval_ms,
                rebuild_available && has_ready_backups,
            ));
        }
        if accounts.is_empty() && !soft_candidates.is_empty() {
            soft_fallback = true;
            soft_candidates.sort_by_key(|(wait, _)| *wait);
            accounts.extend(soft_candidates.drain(..).map(|(_, account)| account));
        }
        if accounts.is_empty() {
            if request.capability_fallback_from.is_some() {
                return Err(native_error(
                    503,
                    "capability_fallback_no_compatible_account",
                    "No compatible account is available within this API key's model scope",
                )
                .with_retry_after(closest_cooldown));
            }
            return Err(native_no_available_account_error(
                true,
                closest_cooldown,
                false,
                collection.max_retry_interval_ms,
            ));
        }
        // Each newly cooled candidate is removed once. Reuse the remaining
        // admission budget instead of granting another full wait per account.
        use_affinity = false;
        admission_settings
            .get_or_insert_with(|| collection.clone())
            .account_concurrency_wait_ms = admission_deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as u64;
    };
    let preflight_fallback = local_fallbacks.remove(&account.id);
    check_budget_pricing(&collection, key, &upstream_model)?;
    let selected_official = account.official_registration_id.clone();
    let source_id = account.id.clone();
    // Capture the grant before credential refresh or any other preparation await.
    // Re-reading a new grant after an old preparation failed would bless stale work.
    let official_snapshot = if native_official_fallback_operation(host, caller, &request) {
        match selected_official.as_deref() {
            Some(id) if !source_id.starts_with(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX) => Some(
                crate::modules::chatgpt_plan::official_route_snapshot(
                    id,
                    &source_id,
                    &upstream_model,
                )
                .await
                .map_err(|_| {
                    // The rejection is local and names its candidate: attach the
                    // account so the request layer can try another compatible
                    // account instead of failing the whole request, and so
                    // diagnostics tell which account's authorization went stale.
                    native_error(
                        409,
                        "official_fallback_authorization_changed",
                        "Selected official authorization changed before preparation",
                    )
                    .with_local_rejected_account(source_id.clone())
                })?,
            ),
            _ => None,
        }
    } else {
        None
    };
    let local_oauth = !request.force_refresh
        && !account.is_api_key_auth()
        && !account.is_web_session_auth()
        && !account.is_agent_identity_auth()
        && !native_is_chatgpt_plan_account(&account)
        && preflight_fallback.is_none();
    let route_result = native_route_for_reserved_account(
        host,
        &collection,
        account,
        upstream_model,
        request.force_refresh,
        permit,
        matches!(
            request.auxiliary.as_deref(),
            Some("responses.websocket" | "realtime")
        ),
    )
    .await;
    let mut route = match route_result {
        Ok(route) => route,
        // This candidate was rejected locally, before it could be sent
        // upstream. Let the request layer decide whether its history can be
        // safely routed elsewhere; the host cannot inspect that history.
        Err(error) if error.code == "quota_reserved" => {
            return Err(error.with_local_rejected_account(source_id));
        }
        // Only failures of this account's credentials precede inference.
        // Leave shared worker failures, proxy setup and upstream retries alone.
        Err(error) if local_oauth && error.oauth_preparation_failed() => {
            return Err(error.with_local_rejected_account(source_id));
        }
        Err(error)
            if official_snapshot.is_some() && native_official_prepare_recoverable(&error) =>
        {
            let snapshot = official_snapshot.expect("official snapshot checked");
            let failure = native_contract::OfficialFallbackFailure {
                status: error.status,
                code: error.code.to_string(),
                message: Some(error.message.clone()),
                retry_after: error.retry_after,
                trigger_stage: "preflight",
            };
            native_prepare_official_local_fallback(
                host,
                caller,
                request.clone(),
                NativeOfficialLocalIntent { snapshot, failure },
                &scope_fingerprint,
            )
            .await?
        }
        Err(error) => return Err(error),
    };
    if let Some(intent) = preflight_fallback {
        route = native_attach_official_fallback(host, caller, route, intent, &scope_fingerprint)
            .await?;
    } else if route.chatgpt_plan {
        route.authorization_scope_fingerprint = Some(scope_fingerprint);
    }
    let source = if request.preferred_account_id.is_some() || request.target_account_id.is_some() {
        CodexAffinitySource::Pinned
    } else if spread_parent == Some(route.account_id.as_str()) {
        CodexAffinitySource::Parent
    } else if !use_affinity || preferred.as_deref() != Some(route.account_id.as_str()) {
        CodexAffinitySource::Assigned
    } else if from_parent {
        CodexAffinitySource::Parent
    } else {
        CodexAffinitySource::Reused
    };
    let account_id = route.account_id.clone();
    let publish = collection.session_affinity && affinity_enabled;
    let rotate = !native_api::execution::has_thread_choice();
    // Hold the same-session selection guard through publication. Dropping a
    // rejected candidate releases it without changing either scheduling state.
    Ok((route, Box::pin(async move {
        let _guard = _selection_guard;
        if rotate {
            native_commit_routing_cursor(host, &routing_namespace, &account_id);
        }
        if publish && host.binding_epoch.load(Ordering::Acquire) == binding_epoch {
            let mut bindings = host.bindings.lock().await;
            if host.binding_epoch.load(Ordering::Acquire) == binding_epoch {
                return bindings.commit_publish_if_current(
                    host,
                    binding_keys,
                    &binding_snapshot,
                    parent_key.as_deref(),
                    &account_id,
                    source,
                    now_ms(),
                );
            }
        }
        None
    })))
}

const NATIVE_ACTIVE_SESSION_BALANCE_WINDOW_MS: i64 = 15 * 60 * 1000;
const NATIVE_COLD_LOW_HEADROOM_PERCENT: i32 = 20;

fn native_accounts_with_capacity(
    host: &NativeHostBridge,
    collection: &CodexLocalAccessCollection,
    accounts: &[CodexAccount],
) -> HashSet<String> {
    let gates = host.gates.lock().ok();
    if gates.as_ref().is_none_or(|map| map.is_empty()) {
        return accounts.iter().map(|account| account.id.clone()).collect();
    }
    let map = gates.as_ref().expect("checked non-empty");
    accounts
        .iter()
        .filter(|account| {
            let limit = effective_account_concurrency_limit(collection, &account.id);
            limit == 0
                || map
                    .get(&format!("{}:{}", account.id, limit))
                    .map_or(true, |gate| gate.available_permits() > 0)
        })
        .map(|account| account.id.clone())
        .collect()
}

fn native_account_relay_flag(
    account: &CodexAccount,
    collection: &CodexLocalAccessCollection,
    search: bool,
    automatic: bool,
) -> bool {
    if search {
        account.is_api_key_auth()
    } else if automatic {
        automatic_api_service_provider_route_eligible(account, || {
            native_automatic_upstream_models(collection, account)
        }) && !codex_account::is_grok_upstream_provider(account)
    } else {
        false
    }
}

fn native_is_native_oauth_subscription(account: &CodexAccount) -> bool {
    !account.is_api_key_auth()
        && !account.is_agent_identity_auth()
        && !account.is_web_session_auth()
}

fn native_is_pro_or_higher_plan(account: &CodexAccount) -> bool {
    let key = normalize_plan_key(account.plan_type.as_deref());
    matches!(
        key.as_str(),
        "pro" | "enterprise" | "edu" | "health" | "gov" | "teachers"
    ) || normalize_auth_file_plan_type(account.auth_file_plan_type.as_deref()).is_some()
        || normalize_auth_file_plan_type(account.plan_type.as_deref()).is_some()
}

fn native_strict_non_pro_plan_rank(account: &CodexAccount, now_ms: i64) -> Option<i32> {
    // Require explicit, recognizable non-Pro plan metadata for child spread;
    // never coerce missing/blank/unknown plans to Free here.
    let raw = account.plan_type.as_deref()?.trim();
    if raw.is_empty() || native_is_pro_or_higher_plan(account) {
        return None;
    }
    let normalized = raw.to_ascii_lowercase();
    let rank = if normalized.contains("business")
        || normalized.contains("team")
        || normalized.contains("plus")
    {
        300
    } else if normalized.contains("go") {
        200
    } else if normalized.contains("free") {
        100
    } else {
        return None;
    };
    if rank > 100
        && !codex_account::is_pending_oauth_account(account)
        && resolve_subscription_expiry_ms(account).is_some_and(|expiry| expiry <= now_ms)
    {
        return Some(100);
    }
    Some(rank)
}

fn native_child_spread_eligible_ids(
    parent_account_id: &str,
    accounts: &[CodexAccount],
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    effective_quotas: &HashMap<String, EffectiveAccountQuota>,
    has_capacity: &HashSet<String>,
    relay_flags: &HashMap<String, bool>,
    audio_deferred: &HashSet<String>,
    route_now_ms: i64,
) -> HashSet<String> {
    if accounts.len() < 2 {
        return HashSet::new();
    }
    let Some(parent) = accounts.iter().find(|account| account.id == parent_account_id) else {
        return HashSet::new();
    };
    if !native_is_native_oauth_subscription(parent)
        || effective_account_concurrency_limit(collection, &parent.id) != 1
    {
        return HashSet::new();
    }
    let Some(parent_rank) = native_strict_non_pro_plan_rank(parent, route_now_ms) else {
        return HashSet::new();
    };
    let pinned = |id: &str| {
        key.and_then(|k| k.priority_account_ids.iter().position(|v| v == id))
            .unwrap_or(usize::MAX)
    };
    let relay = |id: &str| relay_flags.get(id).copied().unwrap_or(false);
    let leading = &accounts[0];
    let leading_tier = (
        account_usage_priority(native_account_routing_rule(leading, collection)),
        relay(&leading.id),
        pinned(&leading.id),
        audio_deferred.contains(&leading.id),
    );
    let parent_tier = (
        account_usage_priority(native_account_routing_rule(parent, collection)),
        relay(&parent.id),
        pinned(&parent.id),
        audio_deferred.contains(&parent.id),
    );
    // Active child spread may only promote peers that match the scheduler's
    // full leading tier (priority, native-over-relay, API-key pin, audio hint).
    if parent_tier != leading_tier {
        return HashSet::new();
    }

    accounts
        .iter()
        .filter(|peer| {
            if peer.id == parent.id
                || !native_is_native_oauth_subscription(peer)
                || !has_capacity.contains(&peer.id)
            {
                return false;
            }
            let peer_tier = (
                account_usage_priority(native_account_routing_rule(peer, collection)),
                relay(&peer.id),
                pinned(&peer.id),
                audio_deferred.contains(&peer.id),
            );
            if peer_tier != parent_tier {
                return false;
            }
            if native_strict_non_pro_plan_rank(peer, route_now_ms) != Some(parent_rank) {
                return false;
            }
            let floors = configured_pool_quota_floors(collection, peer);
            effective_quotas
                .get(&peer.id)
                .and_then(|quota| quota.usable_headroom_f64(floors))
                .is_some_and(|usable| usable >= f64::from(NATIVE_COLD_LOW_HEADROOM_PERCENT))
        })
        .map(|peer| peer.id.clone())
        .collect()
}

fn native_child_spread_reorder(
    accounts: &mut Vec<CodexAccount>,
    parent_id: &str,
    eligible_ids: &HashSet<String>,
    collection: &CodexLocalAccessCollection,
    effective_quotas: &HashMap<String, EffectiveAccountQuota>,
    active_counts: &HashMap<String, usize>,
) {
    let mut eligible = Vec::new();
    let mut parent = Vec::with_capacity(1);
    let mut others = Vec::new();
    for (idx, account) in accounts.drain(..).enumerate() {
        if eligible_ids.contains(&account.id) {
            eligible.push((idx, account));
        } else if account.id == parent_id {
            parent.push(account);
        } else {
            others.push(account);
        }
    }
    let use_quota_buckets =
        collection.routing_strategy == CodexLocalAccessRoutingStrategy::QuotaHighFirst;
    eligible.sort_by_cached_key(|(idx, account)| {
        let active = active_counts.get(&account.id).copied().unwrap_or(0);
        let bucket = if use_quota_buckets {
            let floors = configured_pool_quota_floors(collection, account);
            let usable = effective_quotas
                .get(&account.id)
                .and_then(|q| q.usable_headroom_f64(floors));
            usable.map_or(1, |value| -((value.floor() as i32) / 5))
        } else {
            0
        };
        (active, bucket, *idx)
    });
    accounts.extend(eligible.into_iter().map(|(_, account)| account));
    accounts.extend(parent);
    accounts.extend(others);
}

fn native_balance_cold_quota_high_first(
    accounts: &mut [CodexAccount],
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    effective_quotas: &HashMap<String, EffectiveAccountQuota>,
    active_counts: &HashMap<String, usize>,
    has_capacity: &HashSet<String>,
    relay_flags: &HashMap<String, bool>,
) {
    accounts.sort_by_cached_key(|account| {
        let priority = account_usage_priority(native_account_routing_rule(account, collection));
        // Preserve upstream native-over-relay precedence for search/automatic
        // requests before API-key pin order.
        let relay = relay_flags.get(&account.id).copied().unwrap_or(false);
        let pinned = key
            .and_then(|k| k.priority_account_ids.iter().position(|v| v == &account.id))
            .unwrap_or(usize::MAX);
        let busy = !has_capacity.contains(&account.id);
        let floors = configured_pool_quota_floors(collection, account);
        let usable = effective_quotas
            .get(&account.id)
            .and_then(|q| q.usable_headroom_f64(floors));
        let low_headroom =
            usable.map_or(true, |value| value < f64::from(NATIVE_COLD_LOW_HEADROOM_PERCENT));
        let active = active_counts.get(&account.id).copied().unwrap_or(0);
        let usable_bucket = usable.map_or(1, |value| -((value.floor() as i32) / 5));
        let high_plan = -i64::from(resolve_plan_rank(account).unwrap_or(-1));
        (
            std::cmp::Reverse(priority),
            relay,
            pinned,
            busy,
            low_headroom,
            active,
            usable_bucket,
            high_plan,
        )
    });
}

// Keep genuine service/model-scope failures separate from a pool whose
// compatible credentials are positively known to have exhausted usage.
fn native_no_available_account_error(
    had_compatible_candidates: bool,
    closest_cooldown: Option<Duration>,
    any_candidate_usage_exhausted: bool,
    max_retry_interval_ms: u64,
) -> native_contract::ServiceError {
    let message = if had_compatible_candidates {
        if let Some(wait) = closest_cooldown {
            let secs = wait.as_secs().max(1);
            if any_candidate_usage_exhausted {
                format!(
                    "All compatible accounts for this model are temporarily unavailable (cooling or quota exhausted); retry after ~{secs}s"
                )
            } else {
                format!(
                    "All compatible accounts for this model are temporarily cooling; retry after ~{secs}s"
                )
            }
        } else {
            "No compatible account is available for this model".to_string()
        }
    } else {
        "No compatible account is available for this model".to_string()
    };
    native_cooldown_error("no_available_account", &message, closest_cooldown, max_retry_interval_ms)
}

fn native_binding_unavailable_error(wait: Option<Duration>) -> native_contract::ServiceError {
    native_error(
        409,
        "account_binding_unavailable",
        "The connection's account is no longer available; reconnect with full input",
    )
    .with_retry_after(wait)
}

fn native_account_cooling_error(
    wait: Duration,
    max_retry_interval_ms: u64,
    try_ready_backup: bool,
) -> native_contract::ServiceError {
    let seconds = wait.as_secs().max(1);
    let message = format!(
        "The original account is temporarily cooling; retry this conversation in about {seconds} seconds"
    );
    // A verified rebuild with a ready backup should try the pool immediately.
    let auto_wait = if try_ready_backup { 0 } else { max_retry_interval_ms };
    native_cooldown_error("account_cooling", &message, Some(wait), auto_wait)
}

fn native_cooldown_error(
    code: &'static str,
    message: &str,
    wait: Option<Duration>,
    max_retry_interval_ms: u64,
) -> native_contract::ServiceError {
    // Codex sleeps through Retry-After even when the gateway has spent its
    // retry budget. Keep longer waits as recovery information in the body.
    let mut error = native_error(503, code, message);
    let effective_max = if matches!(
        code,
        "account_cooling" | "no_available_account" | "usage_limit_reached"
    ) {
        crate::modules::codex_native_api::contract::recoverable_route_cooldown_wait_limit(
            Duration::from_millis(max_retry_interval_ms),
        )
    } else {
        Duration::from_millis(max_retry_interval_ms)
    };
    if let Some(wait) = wait {
        if wait <= effective_max {
            error = error.with_retry_after(Some(wait));
        } else {
            error = error.with_error_details(json!({"resets_in_seconds": wait.as_secs().max(1)}));
        }
    }
    error
}

// Keep the routing code for internal failover. Only the terminal response
// to an unpinned caller should tell the client to stop rate-limit retries.
fn terminal_pool_floor(
    mut error: native_contract::ServiceError, pool_reset_ms: Option<i64>,
) -> native_contract::ServiceError {
    if error.response_error.as_ref().is_some_and(|details| details["confirmation_pending"] == true) {
        return error;
    }
    let bound_reset_ms = error.response_error.as_ref()
        .and_then(|details| details["resets_at"].as_i64())
        .and_then(|at| at.checked_mul(1000));
    let now = now_ms();
    let reset_ms = pool_reset_ms.into_iter().chain(bound_reset_ms).filter(|at| *at > now).min();
    if let Some(details) = error.response_error.as_mut() {
        details["type"] = json!("usage_limit_reached");
        if let Some(at) = reset_ms {
            details["resets_at"] = json!(at / 1000);
        } else if let Some(object) = details.as_object_mut() {
            object.remove("resets_at");
        }
    }
    error.with_retry_after(reset_ms.map(|at| Duration::from_millis((at - now) as u64)))
}

fn native_usage_exhausted_error(wait: Option<Duration>) -> native_contract::ServiceError {
    let message = "All compatible accounts have exhausted their usage quota; wait for quota reset or select an account with available quota";
    let reset_at = wait
        .and_then(|delay| chrono::TimeDelta::from_std(delay).ok())
        .and_then(|delay| chrono::Utc::now().checked_add_signed(delay))
        .map(|reset| reset.timestamp());
    native_terminal_usage_error(message, wait, reset_at)
}

fn native_included_quota_exhaustion(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
    model: &str,
    now: i64,
) -> Option<AccountQuotaCooldown> {
    if native_is_reserve_model(model) || native_is_chatgpt_plan_account(account) {
        return None;
    }
    pool_account_quota_cooldown(collection, account, now).filter(|quota| quota.active(now))
}

fn native_owner_usage_exhausted_error(
    wait: Option<Duration>,
    reset_at_ms: Option<i64>,
    backup_available: bool,
) -> native_contract::ServiceError {
    let message = crate::modules::i18n::translate(
        &crate::modules::config::get_user_config().language,
        "common.codexUsage.ownerQuotaExhausted",
        &[],
    );
    // Memory cooldowns can be synthetic backoff, including a minimum delay.
    // Only an unshadowed quota snapshot proves an absolute owner reset time.
    let mut error = native_terminal_usage_error(
        &message,
        wait.filter(|_| reset_at_ms.is_some()),
        reset_at_ms.map(|reset| reset / 1000),
    );
    error.owner_quota = Some(native_contract::OwnerQuotaRejection {
        wait,
        binding_unavailable: wait.is_none() && backup_available,
        backup_available,
    });
    error
}

fn native_terminal_usage_error(message: &str, wait: Option<Duration>, reset_at: Option<i64>) -> native_contract::ServiceError {
    let mut details = json!({
        "code": "usage_limit_reached",
        "type": "usage_limit_reached",
        "message": message
    });
    // Codex treats this error type as terminal and shows the optional
    // absolute reset time instead of sleeping through the Retry-After.
    if let Some(reset) = reset_at {
        details["resets_at"] = json!(reset);
    }
    native_error(429, "usage_limit_reached", message)
        .with_retry_after(wait)
        .with_error_details(details)
}

#[cfg(test)]
#[test]
fn native_pool_exhaustion_has_terminal_quota_type_and_known_reset_time() {
    let before = chrono::Utc::now().timestamp();
    let wait = Some(Duration::from_secs(3600));
    let error = native_usage_exhausted_error(wait);
    let after = chrono::Utc::now().timestamp();
    assert_eq!(error.status, 429);
    assert_eq!(error.retry_after, wait);
    let details = error.response_error.unwrap();
    assert_eq!(details["type"], "usage_limit_reached");
    assert_eq!(details["code"], "usage_limit_reached");
    assert!((before + 3600..=after + 3600).contains(&details["resets_at"].as_i64().unwrap()));
    let unknown = native_usage_exhausted_error(None).response_error.unwrap();
    assert!(unknown.get("resets_at").is_none());
}

#[cfg(test)]
#[test]
fn native_cooldown_hints_only_schedule_waits_within_the_retry_budget() {
    let wait = Duration::from_secs(3600);
    let owner = native_account_cooling_error(wait, 10_000, false);
    let pool = native_no_available_account_error(true, Some(wait), true, 10_000);
    for error in [owner, pool] {
        assert_eq!(error.status, 503);
        assert_eq!(error.retry_after, None);
        assert!(error.message.contains("3600"));
        assert_eq!(error.response_error.unwrap()["resets_in_seconds"], 3600);
    }
    let short = Duration::from_secs(1);
    assert_eq!(native_account_cooling_error(short, 10_000, false).retry_after, Some(short));
    assert_eq!(native_account_cooling_error(short, 10_000, true).retry_after, None);
}

async fn native_acquire_selection_guard(
    host: &NativeHostBridge,
    caller: &native_contract::Caller,
    request: &native_contract::RouteRequest,
    wait: Duration,
) -> Result<Option<tokio::sync::OwnedMutexGuard<()>>, native_contract::ServiceError> {
    let Some(identity) = request
        .session_id
        .as_ref()
        .or(request.parent_thread_id.as_ref())
        .or(request.thread_id.as_ref())
    else {
        return Ok(None);
    };
    let key = format!("{}\0{}", caller.id, identity);
    let gate = {
        let mut gates = host.selection_gates.lock().map_err(|_| {
            native_error(
                503,
                "service_unavailable",
                "Session selector is unavailable",
            )
        })?;
        gates.retain(|_, gate| gate.strong_count() > 0);
        if let Some(gate) = gates.get(&key).and_then(std::sync::Weak::upgrade) {
            gate
        } else {
            if gates.len() >= NATIVE_SELECTION_GATE_LIMIT {
                return Err(native_error(
                    503,
                    "session_capacity_reached",
                    "Session selector capacity reached",
                ));
            }
            let gate = Arc::new(TokioMutex::new(()));
            gates.insert(key, Arc::downgrade(&gate));
            gate
        }
    };
    // Serialise only preparation of the same logical session. The global map
    // lock is released before any wait, IO, credential refresh, or stream work.
    timeout(wait, gate.lock_owned())
        .await
        .map(Some)
        .map_err(|_| {
            native_error(
                503,
                "session_selection_busy",
                "Session account selection timed out",
            )
        })
}

fn native_selection_wait_budget(
    collection: &CodexLocalAccessCollection,
    remaining_prepare: Option<Duration>,
) -> Duration {
    remaining_prepare.unwrap_or_else(|| {
        // Direct Host callers have no request scope. Preserve both persisted
        // budgets within the same host validation bounds rather than applying
        // a shorter body-read cap to account preparation.
        Duration::from_millis(
            collection
                .timeouts
                .legacy_request_read_timeout_ms
                .min(LOCAL_ACCESS_TIMEOUT_MAX_MS),
        )
        .max(native_account_concurrency_wait(collection))
    })
}

fn native_account_concurrency_wait(collection: &CodexLocalAccessCollection) -> Duration {
    // Match the host's persisted setting range; the execution deadline may stop
    // preparation sooner, but this layer must not silently replace 120s with 60s.
    Duration::from_millis(
        collection
            .account_concurrency_wait_ms
            .min(ACCOUNT_CONCURRENCY_WAIT_MAX_MS),
    )
}

// Keep the additional admission state on the heap. This function sits inside
// deeply nested HTTP/WS retry futures, including the unprotected fast path.
fn native_acquire_account_permit<'a>(
    host: &'a NativeHostBridge,
    collection: &'a CodexLocalAccessCollection,
    accounts: &'a [CodexAccount],
    reserve_permit: bool,
) -> futures_util::future::BoxFuture<
    'a,
    Result<(usize, Option<Arc<dyn Send + Sync>>), native_contract::ServiceError>,
> {
    Box::pin(async move {
        native_acquire_account_permit_impl(host, collection, accounts, reserve_permit)
            .await
            .map(|(index, permit, _)| (index, permit))
    })
}

// Probe affinity first, then queue across the pool only when all slots are busy.
async fn native_acquire_affinity_permit(
    host: &NativeHostBridge,
    collection: &CodexLocalAccessCollection,
    accounts: &[CodexAccount],
    reserve_permit: bool,
) -> Result<(usize, Option<Arc<dyn Send + Sync>>), native_contract::ServiceError> {
    let mut immediate = collection.clone();
    immediate.account_concurrency_wait_ms = 0;
    match native_acquire_account_permit(host, &immediate, &accounts[..1], reserve_permit).await {
        Err(error) if matches!(error.code, "account_busy" | "quota_reserved") => {}
        result => return result,
    }
    match native_acquire_account_permit(host, &immediate, &accounts[1..], reserve_permit).await {
        Err(error) if matches!(error.code, "account_busy" | "quota_reserved")
            && collection.account_concurrency_wait_ms != 0 =>
        {
            native_acquire_account_permit(host, collection, accounts, reserve_permit).await
        }
        result => result.map(|(index, permit)| (index + 1, permit)),
    }
}

async fn native_acquire_account_permit_impl(
    host: &NativeHostBridge,
    collection: &CodexLocalAccessCollection,
    accounts: &[CodexAccount],
    reserve_permit: bool,
) -> Result<(usize, Option<Arc<dyn Send + Sync>>, bool), native_contract::ServiceError> {
    if !reserve_permit {
        return native_acquire_account_concurrency_permit(host, collection, accounts, false).await;
    }
    let local_reserved = collection.bound_oauth_quota_reserve.is_some()
        && accounts.iter().any(|account| {
            !native_is_chatgpt_plan_account(account)
                && collection.bound_oauth_account_id.as_deref() == Some(account.id.as_str())
        });
    let shared_reserved = quota_reserve_coordinator()
        .lock()
        .ok()
        .is_some_and(|runtime| {
            runtime.strict_policy.as_ref().is_some_and(|(id, _)| {
                accounts
                    .iter()
                    .any(|account| !native_is_chatgpt_plan_account(account) && &account.id == id)
            })
        });
    if !local_reserved && !shared_reserved {
        return native_acquire_account_concurrency_permit(host, collection, accounts, true).await;
    }
    let deadline = Instant::now() + native_account_concurrency_wait(collection);
    let mut candidates: Vec<usize> = (0..accounts.len()).collect();
    let mut last_error = None;
    while !candidates.is_empty() {
        let available: Vec<_> = candidates
            .iter()
            .map(|index| accounts[*index].clone())
            .collect();
        let mut settings = collection.clone();
        settings.account_concurrency_wait_ms = deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as u64;
        let (position, concurrency, queued) =
            native_acquire_account_concurrency_permit(host, &settings, &available, true).await?;
        let index = candidates[position];
        // This check runs after the semaphore wait, against the latest shared evidence.
        let quota = if native_is_chatgpt_plan_account(&accounts[index]) {
            Ok(None)
        } else {
            acquire_quota_admission(collection, &accounts[index])
        };
        match quota {
            Ok(quota) => {
                let permit = if concurrency.is_none() && quota.is_none() {
                    None
                } else {
                    Some(Arc::new((concurrency, quota)) as Arc<dyn Send + Sync>)
                };
                return Ok((index, permit, queued));
            }
            Err(error) if error.code == "quota_reserved" => {
                drop(concurrency);
                last_error = Some(error.with_local_rejected_account(accounts[index].id.clone()));
                candidates.remove(position);
            }
            Err(error) => return Err(error),
        }
    }
    Err(last_error.unwrap_or_else(|| {
        native_error(
            503,
            "no_available_account",
            "No compatible account is available for this model",
        )
    }))
}

// Match Go's account wait queue and release the slot on success, timeout or cancellation.
const NATIVE_ACCOUNT_MAX_WAITING: u64 = 100;
struct NativeAccountWaitGuard<'a>(&'a AtomicU64);
impl Drop for NativeAccountWaitGuard<'_> {
    fn drop(&mut self) { self.0.fetch_sub(1, Ordering::AcqRel); }
}
fn native_account_wait_slot(host: &NativeHostBridge) -> Result<NativeAccountWaitGuard<'_>, native_contract::ServiceError> {
    host.account_waiters.fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| {
        (count < NATIVE_ACCOUNT_MAX_WAITING).then_some(count + 1)
    }).map_err(|_| native_error(429, "account_busy", "Account concurrency wait queue is full"))?;
    Ok(NativeAccountWaitGuard(&host.account_waiters))
}

async fn native_acquire_account_concurrency_permit(
    host: &NativeHostBridge,
    collection: &CodexLocalAccessCollection,
    accounts: &[CodexAccount],
    reserve_permit: bool,
) -> Result<(usize, Option<Arc<dyn Send + Sync>>, bool), native_contract::ServiceError> {
    if accounts.is_empty() {
        return Err(native_error(
            503,
            "no_available_account",
            "No compatible account is available for this model",
        ));
    }
    if !reserve_permit {
        return Ok((0, None, false));
    }
    let limits: Vec<u16> = accounts
        .iter()
        .map(|account| effective_account_concurrency_limit(collection, &account.id))
        .collect();
    if limits.iter().all(|limit| *limit == 0) {
        return Ok((0, None, false));
    }
    let gates: Vec<Option<Arc<Semaphore>>> = {
        let mut gates = host.gates.lock().map_err(|_| {
            native_error(503, "service_unavailable", "Account limiter is unavailable")
        })?;
        gates.retain(|_, gate| Arc::strong_count(gate) > 1);
        accounts
            .iter()
            .zip(limits.iter().copied())
            .map(|(account, limit)| {
                if limit == 0 {
                    None
                } else {
                    Some(
                        gates
                            .entry(format!("{}:{}", account.id, limit))
                            .or_insert_with(|| Arc::new(Semaphore::new(limit as usize)))
                            .clone(),
                    )
                }
            })
            .collect()
    };
    for (index, gate) in gates.iter().enumerate() {
        match gate {
            None => return Ok((index, None, false)),
            Some(gate) => {
                if let Ok(permit) = gate.clone().try_acquire_owned() {
                    return Ok((index, Some(Arc::new(permit)), false));
                }
            }
        }
    }
    if collection.account_concurrency_wait_ms == 0 {
        return Err(native_error(
            429,
            "account_busy",
            "Account concurrency limit reached",
        ));
    }
    let _wait_slot = native_account_wait_slot(host)?;
    // Wait once for any candidate, without multiplying the configured wait by
    // the pool size. Dropping the other futures cancels their reservations.
    let mut waiting: futures_util::stream::FuturesUnordered<_> = gates
        .into_iter()
        .enumerate()
        .filter_map(|(index, gate)| {
            gate.map(|gate| async move { (index, gate.acquire_owned().await) })
        })
        .collect();
    let wait = native_account_concurrency_wait(collection);
    let (index, acquired) = timeout(wait, waiting.next())
        .await
        .map_err(|_| {
            // Snapshot the actual admission policy. The user can edit it before
            // opening the log, and a pool can contain different overrides.
            let scope = if let [account] = accounts {
                let source = if collection.account_concurrency_limits.contains_key(&account.id) {
                    "override"
                } else {
                    "global"
                };
                format!("limit={}, source={source}", limits[0])
            } else {
                format!("candidates={}", accounts.len())
            };
            native_contract::ServiceError::new(
                429,
                "account_busy",
                format!(
                    "Local account concurrency wait timed out (wait_ms={}, {scope}). This routing attempt was not sent upstream.",
                    wait.as_millis()
                ),
            )
        })?
        .ok_or_else(|| native_error(503, "service_unavailable", "Account limiter stopped"))?;
    let permit = acquired
        .map_err(|_| native_error(503, "service_unavailable", "Account limiter stopped"))?;
    Ok((index, Some(Arc::new(permit)), true))
}

async fn native_route_for_reserved_account(
    host: &NativeHostBridge,
    collection: &CodexLocalAccessCollection,
    account: CodexAccount,
    upstream_model: String,
    force_refresh: bool,
    permit: Option<Arc<dyn Send + Sync>>,
    http1_only: bool,
) -> Result<native_contract::Route, native_contract::ServiceError> {
    let account = native_prepare_account(account, force_refresh).await?;
    let credentials = native_account_credentials(account, force_refresh).await?;
    native_route_for_prepared_account(
        host,
        collection,
        credentials,
        upstream_model,
        permit,
        http1_only,
    )
    .await
}

// Share the complete transport-dispatch path with deterministic tests without
// loading a user's linked WorkBuddy account or credentials from disk.
async fn native_route_for_prepared_account(
    host: &NativeHostBridge,
    collection: &CodexLocalAccessCollection,
    credentials: (CodexAccount, axum::http::HeaderMap, String, Option<String>),
    upstream_model: String,
    permit: Option<Arc<dyn Send + Sync>>,
    http1_only: bool,
) -> Result<native_contract::Route, native_contract::ServiceError> {
    let (account, mut headers, base_url, official_authorization_revision) = credentials;
    if account.official_registration_id.is_some()
        && !host
            .selected_authorization_current(
                &account.id,
                account.official_registration_id.as_deref(),
                official_authorization_revision.as_deref(),
            )
            .await
    {
        return Err(native_error(
            409,
            "account_binding_unavailable",
            "Selected official authorization changed",
        ));
    }
    if let Some(error) = native_pool_quota_floor_error(collection, &account, &upstream_model) {
        return Err(error);
    }
    if let Some(reserve) = quota_reserve_policy(collection, &account.id)
        .filter(|_| !native_is_chatgpt_plan_account(&account))
    {
        let runtime = quota_reserve_coordinator().lock().map_err(|_| {
            native_error(503, "quota_unavailable", "Quota admission is unavailable")
        })?;
        if quota_reserve_decision(&reserve, &account, runtime.accounts.get(&account.id)).0 {
            return Err(
                native_error(429, "quota_reserved", "OAuth quota is reserved")
                    .with_retry_after(Some(Duration::from_secs(5))),
            );
        }
    }
    let chatgpt_plan = native_is_chatgpt_plan_account(&account);
    let chatgpt = !account.is_api_key_auth() && !chatgpt_plan;
    for value in headers.values_mut() {
        value.set_sensitive(true);
    }
    let parsed = Url::parse(&base_url)
        .map_err(|_| native_error(400, "invalid_upstream", "Upstream URL is invalid"))?;
    if !matches!(parsed.scheme(), "https" | "http")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(native_error(
            400,
            "invalid_upstream",
            "Upstream URL must be an HTTP(S) base URL without credentials or query",
        ));
    }
    let profile_account = account.clone();
    let profile_permit = NATIVE_ACCOUNT_IO
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| {
            native_error(
                503,
                "identity_profile_unavailable",
                "Installation identity worker is unavailable",
            )
        })?;
    #[cfg(test)]
    let fixture_identity_path = (host.collection_override.is_some()
        && host.account_overrides.contains_key(&account.id))
        .then(|| host.profile_dir.as_ref().map(|path| path.join("fixture-identity.sqlite")))
        .flatten();
    let installation_profile = tokio::task::spawn_blocking(move || {
        let _permit = profile_permit;
        #[cfg(test)]
        if let Some(path) = fixture_identity_path {
            return crate::modules::codex_api_identity::resolve_at(&path, &profile_account);
        }
        crate::modules::codex_api_identity::resolve(&profile_account)
    })
    .await
    .map_err(|_| {
        native_error(
            503,
            "identity_profile_unavailable",
            "Unable to prepare installation identity",
        )
    })?
    .map_err(|_| {
        native_error(
            503,
            "identity_profile_unavailable",
            "Unable to prepare installation identity",
        )
    })?;
    let wire_api = native_wire_api(&account)?;
    let remote_cockpit = crate::modules::codex_remote_service::is_known_account(&account);
    if wire_api == native_contract::WireApi::Responses
        && !chatgpt_plan
        && !remote_cockpit
        && !headers.contains_key("x-xai-token-auth")
    {
        crate::modules::codex_api_identity::apply_headers(&installation_profile, &mut headers)
            .map_err(|_| {
                native_error(
                    503,
                    "identity_profile_unavailable",
                    "Invalid installation identity",
                )
            })?;
    }
    let profile_dir = host.profile_dir.clone();
    let api_service = profile_dir.is_none();
    let member_speed = chatgpt && api_service;
    let default_service_tier = if let Some(speed) = member_speed.then(|| collection.account_speeds.get(&account.id)).flatten() {
        Some(native_contract::RouteServiceTier::MemberOverride(speed.clone()))
    } else if chatgpt {
        tokio::task::spawn_blocking(move || match profile_dir {
            Some(profile) => crate::modules::codex_speed::get_app_speed_config_for_dir(&profile),
            None => crate::modules::codex_speed::get_api_service_app_speed_config(),
        })
        .await
        .ok()
        .and_then(Result::ok)
        .and_then(|config| config.speed.service_tier())
        .map(|tier| {
            if api_service
                && !account.is_agent_identity_auth()
                && !account.is_web_session_auth()
                && account_model_template(&account, &upstream_model)
                    .or_else(|| codex_protocol::known_codex_model_template(&upstream_model))
                    .is_some_and(|model| {
                        model["service_tiers"].as_array().is_some_and(|options| {
                            options.iter().any(|option| option["id"].as_str() == Some(tier))
                        })
                    })
            {
                native_contract::RouteServiceTier::ApiServiceDefault(tier.into())
            } else {
                native_contract::RouteServiceTier::Default(tier.into())
            }
        })
    } else {
        None
    };
    let grok_endpoint = codex_account::is_grok_upstream_provider(&account)
        .then(|| native_grok::official_endpoint(&headers));
    let owner_id = native_account_owner(&account, &base_url);
    let transport_context = NativeTransportContext {
        owner: &owner_id,
        profile: &installation_profile,
        base_url: &base_url,
        wire_api,
        http1_only,
        headers: &headers,
        compact_endpoint: grok_endpoint.as_ref(),
        websocket_endpoint: grok_endpoint.as_ref(),
    };
    // Credentials and the principal may change while preparing Grok/Agent
    // Identity. Build the pool key only from this final route snapshot.
    let (client, proxy, proxy_route, transport_identity) =
        native_http_client(host, collection, &account, &transport_context).await?;
    if headers.contains_key("x-xai-token-auth") {
        crate::modules::grok_client_version::refresh_in_background(client.clone());
    }
    Ok(native_contract::Route {
        client_tool_search: responses_tool_declaration(collection, &account, &upstream_model).0,
        official_fallback_registration_id: None,
        official_fallback_authorization_revision: None,
        authorization_scope_fingerprint: None,
        official_fallback_failure: None,
        session_affinity: None,
        continuity_account_id: account
            .official_registration_id
            .as_ref()
            .map(|id| format!("{}{id}", codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)),
        official_registration_id: account.official_registration_id.clone().or_else(|| {
            account
                .id
                .strip_prefix(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)
                .map(str::to_owned)
        }),
        account_id: account.id.clone(),
        owner_id,
        // The final Cockpit host owns account installation rewriting. Preserve
        // the client's installation until that host records its request scope.
        installation_profile: (!chatgpt_plan && !remote_cockpit).then_some(installation_profile),
        official_authorization_revision,
        transport_identity: Some(transport_identity),
        base_url,
        model: upstream_model,
        headers,
        client,
        proxy_url: proxy,
        proxy_route,
        chatgpt,
        chatgpt_plan,
        wire_api,
        compact_endpoint: grok_endpoint.clone(),
        websocket_endpoint: grok_endpoint,
        permit,
        default_service_tier,
    })
}
fn native_chatgpt_plan_auxiliary_error(operation: &str) -> native_contract::ServiceError {
    let message = if operation == "search" {
        "This gateway's official-authorization route does not implement the standalone Codex /alpha/search endpoint. Use the original local Codex gateway for this endpoint. Responses web_search is a separate capability."
            .to_string()
    } else {
        format!("This gateway's official-authorization route does not implement standalone operation '{operation}'. Select a compatible service account for this endpoint.")
    };
    native_error(400, "subscription_sharing_unsupported_capability", &message)
        .with_error_details(json!({"code":"subscription_sharing_unsupported_capability","message":message,"param":"endpoint"}))
}

fn native_auxiliary_eligible(account: &CodexAccount, operation: Option<&str>) -> bool {
    if codex_account::acp_source(account).is_some() { return false; }
    if native_is_chatgpt_plan_account(account) {
        // A client Responses socket is bridged to public HTTP/SSE. It does not
        // grant access to any additional upstream endpoint or hosted tool.
        return operation.is_none() || operation == Some("responses.websocket");
    }
    let ordinary_oauth = !account.is_api_key_auth()
        && !account.is_agent_identity_auth()
        && !account.is_web_session_auth()
        && !codex_account::is_grok_upstream_provider(account);
    match operation {
        None => true,
        Some("responses.websocket") => true,
        Some("audio.transcriptions") => ordinary_oauth || account.is_api_key_auth(),
        Some("audio.translations" | "audio.speech") => account.is_api_key_auth(),
        Some("search") => ordinary_oauth
            || (account.is_api_key_auth() && !codex_account::is_grok_upstream_provider(account)),
        Some("realtime") => ordinary_oauth,
        Some(_) => false,
    }
}
fn native_operation_model(
    collection: &CodexLocalAccessCollection,
    plan: &NativeModelRoutePlan,
    account: &CodexAccount,
    operation: Option<&str>,
    image_input: bool,
) -> Option<String> {
    let provider_search_model = operation == Some("search") && account.is_api_key_auth();
    // Only the existing OAuth search accepts an omitted model. A provider
    // could otherwise choose an upstream default outside the caller's scope.
    if provider_search_model && plan.model.is_empty() {
        return None;
    }
    if operation.is_none() || operation == Some("responses.websocket") || provider_search_model {
        let model = native_plan_account_model(plan, account)?;
        if !plan.provider
            && native_is_reserve_model(&model)
            && !account_has_gpt_reserve_entitlement(account)
        {
            return None;
        }
        if native_is_spark_model(&model)
            && !account.is_api_key_auth()
            && !account_has_available_spark_quota(account)
        {
            return None;
        }
        let model = if image_input {
            native_plan_vision_model(collection, plan, account, &model)
        } else {
            model
        };
        return if native_is_chatgpt_plan_account(account) {
            native_chatgpt_plan_model(&plan.codex_catalog, account, &model)
        } else {
            Some(model)
        };
    }
    let model = account
        .api_model_mappings
        .iter()
        .find(|mapping| mapping.client_model == plan.model)
        .map(|mapping| mapping.upstream_model.clone())
        .unwrap_or_else(|| plan.model.clone());
    Some(model)
}

fn native_append_image_models(
    catalog: &mut Value,
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    accounts: &[CodexAccount],
    profile_scoped: bool,
) {
    if collection.image_generation_mode == CodexLocalAccessImageGenerationMode::Disabled {
        return;
    }
    let image_ids = native_scoped_image_account_ids(collection, key, profile_scoped);
    let Some(data) = catalog.get_mut("data").and_then(Value::as_array_mut) else {
        return;
    };
    for account in accounts
        .iter()
        .filter(|account| !service_account_paused(collection, &account.id))
        .filter(|account| image_ids.contains(&account.id) && native_eligible(account))
    {
        let family = &collection.image_generation_model;
        let source_models = image_api_model_ids(account);
        let explicit_models = source_models
            .iter()
            .map(String::as_str)
            .filter(|model| image_model_matches_selection(model, family));
        let compatibility_name = (family.trim() == "gpt-image-2.5").then_some("gpt-image-2");
        for model in std::iter::once(family.as_str())
            .chain(explicit_models)
            .chain(compatibility_name)
        {
            if !native_image_source_allowed(collection, account, model)
                || !native_image_model_allowed(collection, key, account, model)
            {
                continue;
            }
            let exposed = key
                .and_then(|key| key.model_prefix.as_ref())
                .filter(|v| !v.is_empty())
                .map(|prefix| format!("{}/{model}", prefix.trim_end_matches('/')))
                .unwrap_or_else(|| model.to_owned());
            let Ok(resolved) = native_image_model_for_public_name(collection, key, &exposed, false)
            else {
                continue;
            };
            if Some(model) == compatibility_name
                && native_image_selection_model(collection, &resolved) != family.trim()
            {
                continue;
            }
            if let Some(entry) = data.iter_mut().find(|entry| entry["id"] == exposed) {
                entry["cockpit_image"] = json!(true);
            } else {
                data.push(json!({"id":exposed,"object":"model","owned_by":"configured-image-source","cockpit_image":true}));
            }
        }
    }
}


#[cfg(test)]
#[path = "codex_local_access_native_owner_quota_tests.rs"]
mod native_owner_quota_tests;
