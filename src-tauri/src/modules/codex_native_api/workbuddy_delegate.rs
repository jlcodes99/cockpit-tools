//! Explicit WorkBuddy native-delegate boundary. This path never enters the
//! generic account selector, HTTP retry engine or conversation rebuild logic.
use std::sync::Arc;

use axum::{
    body::{Body, Bytes},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::Response,
};
use serde_json::{json, Value};

use super::{
    acp_activity::{Activity, Phase},
    acp_local_history::LocalProfile,
    contract::{ServiceError, WorkbuddyDelegateSelection},
    http::Input,
    server::{downstream_response, AppState},
    workbuddy_delegate_protocol::{self as protocol, ToolCatalog},
    workbuddy_delegate_runtime::{self as runtime, LaunchConfig, Owner},
};

pub(super) const BASE_URL: &str = "workbuddy-delegate://native";

pub(super) fn is_workbuddy_model(body: &Value) -> bool {
    body["model"].as_str().is_some_and(|model| {
        model.starts_with("workbuddy/") || model.contains("/workbuddy/")
    })
}

/// Reserved, server-issued references must never fall through to another
/// provider after key reconfiguration, process loss or gateway restart.
pub(super) fn has_native_reference(body: &Value) -> bool {
    body.get("previous_response_id")
        .and_then(Value::as_str)
        .is_some_and(|id| id.starts_with("resp_wb_"))
        || body
            .get("input")
            .and_then(Value::as_array)
            .is_some_and(|items| {
                items.iter().any(|item| {
                    ["call_id", "id"].iter().any(|field| {
                        item.get(field).and_then(Value::as_str).is_some_and(|id| {
                            id.starts_with("call_wb_")
                                || id.starts_with("resp_wb_")
                                || id.starts_with("msg_wb_")
                        })
                    })
                })
            })
}

fn has_assistant_history(body: &Value) -> bool {
    body.get("input")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items.iter().any(|item| {
                item.get("role").and_then(Value::as_str) == Some("assistant")
                    || item.get("type").and_then(Value::as_str) == Some("reasoning")
            })
        })
}

fn unsupported(message: &str) -> ServiceError {
    ServiceError::new(400, "workbuddy_delegate_unsupported", message)
}

fn validate_request(body: &Value, effort: &str) -> Result<(), ServiceError> {
    if body.get("conversation").is_some_and(|v| !v.is_null()) {
        return Err(unsupported("Use the pinned native-delegate thread or previous_response_id, not a hosted conversation"));
    }
    for key in ["background", "store"] {
        if body.get(key).and_then(Value::as_bool) == Some(true) {
            return Err(unsupported(
                "Hosted background execution and stored responses are not supported",
            ));
        }
    }
    if body
        .get("truncation")
        .and_then(Value::as_str)
        .is_some_and(|s| s != "disabled")
    {
        return Err(unsupported(
            "Automatic truncation cannot rebuild a live native-delegate session",
        ));
    }
    if body
        .get("tool_choice")
        .is_some_and(|v| !v.is_null() && !matches!(v.as_str(), Some("auto" | "none")))
    {
        return Err(unsupported(
            "ACP supports automatic or disabled tool selection",
        ));
    }
    if body
        .get("service_tier")
        .and_then(Value::as_str)
        .is_some_and(|s| !matches!(s, "auto" | "default"))
    {
        return Err(unsupported(
            "OpenAI service tiers do not select a WorkBuddy entitlement",
        ));
    }
    protocol::validate_output_format(body)?;
    if let Some(requested) = body.pointer("/reasoning/effort").filter(|v| !v.is_null() && !effort.is_empty()) {
        if requested.as_str() != Some(effort) {
            return Err(ServiceError::new(400, "workbuddy_reasoning_effort_mismatch", "The requested reasoning effort must match this dedicated profile's verified WorkBuddy effort"));
        }
    }
    ToolCatalog::from_tools(body.get("tools"))?;
    protocol::input_items(body)?;
    Ok(())
}

pub(super) fn acp_caller(input: &Input) -> String {
    let Some(instance) = input.headers.get("x-cockpit-acp-instance").and_then(|id| id.to_str().ok()) else {
        return if input.caller.id.starts_with("local-acp:") {
            format!("external:{}", input.caller.id)
        } else { input.caller.id.clone() };
    };
    use sha2::{Digest, Sha256};
    let owner = json!([input.caller.id, instance]);
    format!("acp-{:x}", Sha256::digest(owner.to_string().as_bytes()))
}

fn owner_scope(input: &Input, local: Option<&LocalProfile>) -> String {
    local.map(|profile| profile.scope().to_owned()).unwrap_or_else(|| acp_caller(input))
}

pub(super) async fn continuation(
    state: &AppState, input: &Input, local: Option<&LocalProfile>,
) -> Result<Option<runtime::Continuation>, ServiceError> {
    let (thread, _) = super::identity::acp_ids(&input.headers, &input.body)?;
    let ag = super::antigravity_acp::is_model(&input.body);
    state.workbuddy_delegate.pool_continuation(&owner_scope(input, local), &input.body, thread.as_deref(), ag, local).await
}

pub(super) async fn dispatch(
    state: Arc<AppState>,
    mut input: Input,
    selection: WorkbuddyDelegateSelection,
    compact: bool,
    local: Option<LocalProfile>,
    member_required: bool,
    prediction: Option<super::identity::thread_choice::Prediction>,
) -> Result<Response, ServiceError> {
    // Only the successfully converted Responses body can enter ACP.
    if let Some(error) = input.raw_chat.take().and_then(|raw| raw.conversion_error) {
        input.tracker.fail(&error).await;
        return Err(error);
    }
    // Compatibility clients (notably Messages) require an output budget, but
    // the native CLIs do not provide an equivalent generation limit.
    if let Some(object) = input.body.as_object_mut() {
        object.remove("max_output_tokens");
    }
    let streaming = !compact && input.body["stream"] == true && !protocol::structured_output(&input.body);
    let model = input.body["model"].as_str().unwrap_or_default().to_owned();
    let dispatch = move |progress: Option<super::acp_stream::Progress>| async move {
        let result = dispatch_with_retry(&state, &mut input, selection, compact, progress.as_ref(), local.as_ref(), member_required, prediction.as_ref()).await;
        let result = result.map_err(|mut error| {
            if error.code == "workbuddy_continuation_conflict" {
                let platform = if super::antigravity_acp::is_model(&input.body) { "Antigravity" } else { "WorkBuddy" };
                error.message = crate::modules::i18n::translate(
                    &crate::modules::config::get_user_config().language,
                    "acpSwitch.continuationConflict", &[("platform", platform)],
                );
            }
            error
        });
        if let Err(error) = &result { input.tracker.fail(error).await; }
        result
    };
    if streaming {
        super::acp_stream::run(model, |progress| dispatch(Some(progress))).await
    } else {
        dispatch(None).await
    }
}

async fn dispatch_with_retry(
    state: &Arc<AppState>,
    input: &mut Input,
    mut selection: WorkbuddyDelegateSelection,
    compact: bool,
    progress: Option<&super::acp_stream::Progress>,
    local: Option<&LocalProfile>,
    member_required: bool,
    prediction: Option<&super::identity::thread_choice::Prediction>,
) -> Result<Response, ServiceError> {
    if input.body["input"].as_array().is_some_and(|items| items.iter().any(|i| i["type"] == "additional_tools")) {
        super::client_tool_discovery::promote(&mut input.body)?;
    }
    let reasoning = input.body.get("reasoning").cloned();
    let effort = reasoning.as_ref().and_then(|value| value["effort"].as_str());
    let model = input.body["model"].as_str().unwrap_or_default().to_owned();
    let mut excluded = Vec::new();
    let mut retry_status = None;
    let antigravity = selection.antigravity_source.is_some();
    let mut stop = state.stop.clone();
    let (thread, _) = super::identity::acp_ids(&input.headers, &input.body)?;
    let previous = continuation(state, input, local).await?;
    let can_balance = selection.shared_model_catalog && !member_required && !compact
        && previous.is_none() && !has_native_reference(&input.body) && !has_assistant_history(&input.body)
        && prediction.is_none();
    let owner = Owner {
        caller_id: owner_scope(input, local),
        thread_id: previous.map(|p| p.thread_id).or(thread).unwrap_or_else(|| uuid::Uuid::now_v7().to_string()),
    };
    loop {
        let turn = state.workbuddy_delegate.start_pool_turn(&owner, local.is_some(), stop.clone()).await?;
        // A peer may have completed after initial selection but before this
        // turn took the lock. For CLI profiles only the committed owner may
        // continue, including when acquiring the lock did not have to wait.
        let mut refreshed = false;
        let mut cli_owned = false;
        if (turn.waited || selection.standalone_cli.is_some()) && !member_required
            && selection.shared_model_catalog && excluded.is_empty() {
            if let Some(saved) = continuation(state, input, local).await? {
                cli_owned = selection.standalone_cli.is_some();
                if let Some(member) = saved.preferred.filter(|m| m != &selection.route.account_id) {
                    // An independent login owns its history even if a concurrent
                    // turn was admitted on a different member than expected.
                    let required = (compact || selection.standalone_cli.is_some()) && saved.account_id == member;
                    let current = Box::pin(refresh_member(state, &input.caller, &model, effort,
                        &member, required, antigravity, &excluded)).await?;
                    if current.standalone_cli.is_some() != selection.standalone_cli.is_some() {
                        return Err(super::workbuddy_cli::source_changed());
                    }
                    selection = current;
                    refreshed = true;
                }
            }
        }
        let mut admission = runtime::Admission::new(state.workbuddy_delegate.clone(), owner.clone(), antigravity);
        let balance = can_balance && !cli_owned && !state.workbuddy_delegate.has_owner(&owner);
        Box::pin(admit_member(state, &mut admission, &mut selection, &input.caller,
            &model, effort, &excluded, balance)).await?;
        if admission.waited || (turn.waited && !refreshed) {
            // A member, key, model or prediction grant may have been revoked
            // while queued. Revalidate the exact reservation, never redirect it.
            let current = Box::pin(refresh_member(state, &input.caller, &model, effort,
                &selection.route.account_id, true, antigravity, &excluded)).await?;
            if current.route.owner_id != selection.route.owner_id || !keeps_effort(effort, &selection, &current)
                || current.standalone_cli.is_some() != selection.standalone_cli.is_some()
                || super::workbuddy_cli::crossing(&selection.source_generation, &current.source_generation) {
                return Err(ServiceError::new(409, "thread_account_unavailable",
                    "The queued ACP grant changed").with_upstream_not_sent(true));
            }
            selection = current;
        }
        if admission.waited || turn.waited || (cli_owned && refreshed) {
            // Key rotation preserves the caller ID. Recheck the presented
            // credential itself after the wait, before starting a provider.
            recheck_caller(state, &input.headers, &input.caller).await?;
            if let Some(prediction) = prediction {
                prediction.check(state, &selection.route).await?;
            }
        }
        let current = selection.route.account_id.clone();
        // Restrict just this attempt. A rate-limited pool member must not
        // silently disable capabilities for a subsequent eligible member.
        let parallel = input.body.get("parallel_tool_calls").cloned();
        if !selection.acp_tools.parallel {
            input.body["parallel_tool_calls"] = json!(false);
        }
        let mut original_tools = None;
        if let Some(tools) = input.body.get_mut("tools").and_then(Value::as_array_mut) {
            let allowed = |tool: &Value| (selection.acp_tools.web_search || !super::anthropic_search::is_tool(tool))
                && (selection.image_generation || tool["type"] != "image_generation");
            if tools.iter().any(|tool| !allowed(tool)) {
                original_tools = Some(tools.clone());
                tools.retain(allowed);
            }
        }
        // Only count active turns, not idle CLI processes. Never replay a
        // sent prompt across logins, even if there is no visible output yet.
        let cli = selection.standalone_cli.clone();
        let shared = selection.shared_model_catalog && cli.is_none();
        let running = cli.as_ref().map(|binding| binding.activity.enter());
        let retry = retry_status.zip(excluded.first().map(String::as_str));
        let result = dispatch_inner(state, input, selection, compact, progress, local, retry, &owner, turn).await;
        drop(running);
        drop(admission);
        let Err(error) = result else { return result };
        if let Some(binding) = cli {
            binding.activity.rejected(&error);
            if super::workbuddy_cli::member_unavailable(error.code) || error.status == 401 {
                super::workbuddy_cli::credits::notify_login_change(&binding.member_id);
            }
            return Err(error);
        }
        if !antigravity && error.status == 401
            && matches!(error.code, "acp_authentication_failed" | "acp_pool_member_rejected")
        {
            tracing::warn!(target: "codex_api", "[NativeAPI][workbuddy] stage=acp status=401");
        }
        if !shared || compact || progress.is_some_and(super::acp_stream::Progress::started)
            || !matches!(error.code, "antigravity_acp_initial_rate_limit" | "acp_pool_member_rejected")
            || excluded.contains(&current) {
            return Err(error);
        }
        input.tracker.attempt_error(&error);
        state.host.route_failed_for_model(&current, &model, error.status, error.retry_after,
            matches!(error.status, 401 | 403)).await;
        if member_required {
            return Err(error);
        }
        if let Some(progress) = progress {
            progress.phase(if error.status == 429 { Phase::Quota } else { Phase::Auth });
        }
        if let Some(body) = input.body.as_object_mut() {
            for (key, value) in [("reasoning", reasoning.clone()), ("parallel_tool_calls", parallel)] {
                if let Some(value) = value {
                    body.insert(key.into(), value);
                } else {
                    body.remove(key);
                }
            }
            if let Some(tools) = original_tools {
                body.insert("tools".into(), Value::Array(tools));
            }
        }
        excluded.push(current);
        retry_status.get_or_insert(error.status);
        // The account lookup has its own deadline. A slow ACP response can
        // consume the entire lookup timeout before it reports exhaustion.
        let retry = state.host.workbuddy_delegate_route(&input.caller, &model, None, false, effort, &excluded);
        let next = tokio::select! {
            _ = stop.wait() => return Err(super::lifecycle::stopping_error()),
            result = tokio::time::timeout(state.options.request_timeout, retry) => result
                .map_err(|_| ServiceError::new(504, "workbuddy_grant_timeout", "Timed out selecting another ACP account"))?,
        };
        selection = match next {
            Ok(Some(selection)) if selection.shared_model_catalog
                && selection.antigravity_source.is_some() == antigravity
                && selection.standalone_cli.is_none()
                && !excluded.contains(&selection.route.account_id) => selection,
            // Native pool selection reports an empty candidate list as model
            // unavailable. Preserve the upstream rejection and Retry-After.
            Ok(_) => return Err(error),
            Err(lookup) if matches!(lookup.code, "workbuddy_acp_model_unavailable" | "antigravity_acp_model_unavailable") => return Err(error),
            Err(lookup) => return Err(lookup),
        };
        if let Some(prediction) = prediction {
            prediction.check(state, &selection.route).await?;
        }
    }
}

async fn recheck_caller(
    state: &AppState, headers: &HeaderMap, caller: &super::contract::Caller,
) -> Result<(), ServiceError> {
    let authorized = state.authorize(headers).await
        .map_err(|error| error.with_upstream_not_sent(true))?;
    if authorized.id != caller.id {
        return Err(ServiceError::new(401, "invalid_api_key", "The queued API key is no longer valid")
            .with_upstream_not_sent(true));
    }
    Ok(())
}

async fn refresh_member(
    state: &AppState,
    caller: &super::contract::Caller,
    model: &str,
    effort: Option<&str>,
    member: &str,
    required: bool,
    antigravity: bool,
    excluded: &[String],
) -> Result<WorkbuddyDelegateSelection, ServiceError> {
    let mut stop = state.stop.clone();
    let lookup = state.host.workbuddy_delegate_route(caller, model, Some(member), required, effort, excluded);
    let selected = tokio::select! {
        _ = stop.wait() => return Err(super::lifecycle::stopping_error()),
        result = tokio::time::timeout(state.options.request_timeout, lookup) => result
            .map_err(|_| ServiceError::new(504, "workbuddy_grant_timeout", "Timed out checking the queued ACP grant"))??,
    };
    selected.filter(|s| (!required || s.route.account_id == member)
        && s.antigravity_source.is_some() == antigravity)
        .ok_or_else(|| ServiceError::new(409, "thread_account_unavailable",
            "The queued ACP account is no longer available").with_upstream_not_sent(true))
}

// An explicit level supported by the selected model must survive a peer
// lookup. Models with no level selector may ignore a stale desktop setting.
fn keeps_effort(
    requested: Option<&str>,
    selected: &WorkbuddyDelegateSelection,
    next: &WorkbuddyDelegateSelection,
) -> bool {
    requested != Some(selected.effort.as_str()) || selected.effort.is_empty() || next.effort == selected.effort
}

// A busy account is not a failed upstream attempt. Re-run the existing
// scoped selector only for independent requests; do not modify retry state.
async fn admit_member(
    state: &AppState,
    admission: &mut runtime::Admission,
    selection: &mut WorkbuddyDelegateSelection,
    caller: &super::contract::Caller,
    model: &str,
    effort: Option<&str>,
    excluded: &[String],
    balance: bool,
) -> Result<(), ServiceError> {
    let mut stop = state.stop.clone();
    let mut lookups = 0;
    while !admission.acquire(&selection.route.owner_id, balance, stop.clone()).await? {
        lookups += 1;
        if lookups > 64 {
            return Err(ServiceError::new(429, "account_busy", "Local ACP members are busy")
                .with_upstream_not_sent(true));
        }
        let mut unavailable = admission.busy_members();
        // A permit may already have been released between the two snapshots.
        if !unavailable.contains(&selection.route.owner_id) {
            continue;
        }
        let busy_count = unavailable.len();
        // Only exclude accounts that are still saturated or rejected by
        // the provider. A previously busy member may already be free.
        unavailable.extend_from_slice(excluded);
        let lookup = state.host.workbuddy_delegate_route(caller, model, None, false, effort, &unavailable);
        let peer = tokio::select! {
            _ = stop.wait() => return Err(super::lifecycle::stopping_error()),
            result = tokio::time::timeout(admission.lookup_timeout(state.options.request_timeout), lookup) =>
                result.map_err(|_| admission.lookup_timeout_error())?,
        };
        match peer {
            Ok(Some(next)) if next.shared_model_catalog
                && next.antigravity_source.is_some() == selection.antigravity_source.is_some()
                && next.standalone_cli.is_some() == selection.standalone_cli.is_some()
                && !unavailable.contains(&next.route.owner_id)
                && keeps_effort(effort, selection, &next) => {
                *selection = next;
                continue;
            }
            Err(error) if !matches!(error.code, "workbuddy_acp_model_unavailable"
                | "antigravity_acp_model_unavailable" | "workbuddy_acp_effort_unavailable"
                | "antigravity_acp_effort_unavailable" | "workbuddy_delegate_source_unavailable"
                | "antigravity_acp_source_unavailable")
                && !(selection.standalone_cli.is_some() && super::workbuddy_cli::member_unavailable(error.code))
                => return Err(error),
            _ => {}
        }
        if admission.acquire_or_wait(&selection.route.owner_id, true, Some(&unavailable[..busy_count]), stop.clone()).await? {
            break;
        }
    }
    Ok(())
}

async fn dispatch_inner(
    state: &Arc<AppState>,
    input: &mut Input,
    selection: WorkbuddyDelegateSelection,
    compact: bool,
    progress: Option<&super::acp_stream::Progress>,
    local: Option<&LocalProfile>,
    retry: Option<(u16, &str)>,
    owner: &Owner,
    turn: runtime::TurnGuard,
) -> Result<Response, ServiceError> {
    let expected_base = if selection.antigravity_source.is_some() { "antigravity-acp://native" } else { BASE_URL };
    // A legacy dedicated key keeps its Codex alias as account_id. Only
    // owner_id identifies the WorkBuddy member whose CLI was selected.
    if selection.standalone_cli.as_ref().is_some_and(|cli| cli.member_id != selection.route.owner_id) {
        return Err(super::workbuddy_cli::source_changed());
    }
    if selection.route.base_url != expected_base || selection.route.account_id.is_empty() {
        return Err(ServiceError::new(
            500,
            "invalid_workbuddy_delegate_grant",
            "The native-delegate route is not configured correctly",
        ));
    }
    let inline_summary = !compact && super::identity::is_summary_request(&input.headers, &input.body)?
        && input.body["input"].as_array().and_then(|items| items.last())
            .is_some_and(|last| last["role"] == "user");
    if inline_summary {
        // A summary is a text response, even when Codex supplied earlier tool declarations.
        input.body["tools"] = json!([]);
        input.body["tool_choice"] = json!("none");
    }
    if compact {
        if let Some(items)=input.body["input"].as_array_mut() {
            items.retain(|item|item["type"]!="compaction_trigger");
        }
    }
    if selection.antigravity_source.is_some()
        && !selection.effort.is_empty() && input.body.pointer("/reasoning/effort").is_none_or(Value::is_null)
    {
        if !input.body["reasoning"].is_object() { input.body["reasoning"] = json!({}); }
        input.body["reasoning"]["effort"] = json!(selection.effort);
    }
    if selection.effort.is_empty() {
        // Antigravity also reads the body when reusing an existing ACP session.
        if let Some(reasoning) = input.body.get_mut("reasoning").and_then(Value::as_object_mut) {
            reasoning.remove("effort");
        }
    }
    validate_request(&input.body, &selection.effort)?;
    let requested_model = input
        .body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default();
    input
        .tracker
        .routed(&input.caller, &selection.route, requested_model);
    input.tracker.request_metadata(&input.body);
    let (thread, turn_id) = super::identity::acp_ids(&input.headers, &input.body)?;
    let previous = continuation(state, input, local).await?;
    let native_reference = has_native_reference(&input.body);
    if previous.is_none() && selection.standalone_cli.is_some() && native_reference {
        // A lost desktop checkpoint must never silently become a CLI turn.
        return Err(super::workbuddy_cli::source_changed());
    }
    if previous.is_none() && (native_reference || has_assistant_history(&input.body)) {
        let items = protocol::input_items(&input.body)?;
        // Native authorization is already resolved. If the response index has
        // been cleared, a new question needs no access to the lost response.
        // Only a verified local thread can use the ID to match its own rollout.
        if !compact && protocol::standalone_question(&input.body) {
            if local.is_none() || thread.is_none() {
                input.body.as_object_mut().unwrap().remove("previous_response_id");
            }
        } else if ((compact || native_reference) && thread.is_none())
            || protocol::recovery_turn(&items).is_none()
        {
            return Err(ServiceError::new(409, "workbuddy_delegate_session_lost",
                "The original ACP session is unavailable and the request lacks recoverable history"));
        }
    }
    let mut notice = None;
    if let Some(previous) = previous {
        if previous.thread_id != owner.thread_id {
            return Err(ServiceError::new(409, "workbuddy_continuation_conflict", "The ACP thread changed during admission"));
        }
        let changed = previous.account_id != selection.route.account_id;
        if super::workbuddy_cli::crossing(&previous.source_generation, &selection.source_generation) {
            return Err(super::workbuddy_cli::source_changed());
        }
        if (changed && !selection.shared_model_catalog && local.is_none())
            || (!changed && !previous.source_generation.is_empty() && previous.source_generation != selection.source_generation
                && !runtime::legacy_workbuddy_scope(&previous.source_generation, &selection.source_generation)
                && (compact || input.body["previous_response_id"].is_string()
                    || !protocol::fresh_user_turn(&protocol::input_items(&input.body)?)))
        {
            return Err(ServiceError::new(403, "workbuddy_delegate_source_changed", "This response belongs to another ACP source"));
        }
        if changed && !compact {
            let was_ag = previous.account_id.starts_with("antigravity-oauth:");
            notice = Some((previous.account_id, if was_ag != selection.antigravity_source.is_some() {
                "acpSwitch.platform"
            } else {
                "acpSwitch.account"
            }));
        }
    }
    let thread_id = owner.thread_id.clone();
    input.tracker.check_quota_before_send()?;
    input.tracker.start_turn()?;
    input.tracker.begin_attempt(if selection.antigravity_source.is_some() {
        "antigravity-acp"
    } else {
        "workbuddy-native-delegate"
    });
    let notice = match retry {
        Some((429, id)) => Some((id.to_owned(), "acpSwitch.quota")),
        Some((_, id)) => Some((id.to_owned(), "acpSwitch.auth")),
        None => notice,
    };
    let platform = if selection.antigravity_source.is_some() { "Antigravity" } else { "WorkBuddy" };
    if let (Some(progress), Some(profile)) = (progress, local) {
        if progress.activity.get().is_none() {
            if let Some(activity) = Activity::new(profile, &thread_id, platform, &selection.route.model) {
                let _ = progress.activity.set(activity);
            }
        }
        match notice.as_ref().map(|(_, key)| *key) {
            Some("acpSwitch.platform") => progress.phase(Phase::Platform),
            Some("acpSwitch.account") => progress.phase(Phase::Switching),
            _ => {}
        }
    }
    // Desktop status belongs to the local quota footer, never to the transcript.
    // External clients retain their configured account failover notifications.
    let notice = if let Some((from_id, key)) = notice.filter(|(_, key)| {
        local.is_none() && *key != "acpSwitch.platform"
    }) {
        let reason = crate::modules::i18n::translate(&crate::modules::config::get_user_config().language,
            key, &[("to", platform)]);
        state.host.switch_notice(&input.caller, &from_id, &selection.route.account_id,
            &selection.route.model, reason).await
    } else { None };
    if let Some(progress) = progress {
        progress.queue_notice(notice.clone());
    }
    // Polled only after an initial catalog failure. A desktop login, key
    // or member can change during the cooldown. Keep the original grant and
    // replace only the short-lived access token of the same verified source.
    let retry_token = Box::pin(async {
        recheck_caller(state, &input.headers, &input.caller).await?;
        let current = refresh_member(
            state, &input.caller, input.body["model"].as_str().unwrap_or_default(),
            input.body.pointer("/reasoning/effort").and_then(Value::as_str),
            &selection.route.account_id, true, false, &[],
        ).await.map_err(|error| error.with_upstream_not_sent(true))?;
        if current.route.owner_id != selection.route.owner_id
            || current.route.model != selection.route.model
            || current.source_generation != selection.source_generation
            || current.domestic != selection.domestic
            || current.effort != selection.effort
            || current.shared_model_catalog != selection.shared_model_catalog
            || current.image_generation != selection.image_generation
            || current.acp_tools != selection.acp_tools
        {
            return Err(ServiceError::new(409, "workbuddy_delegate_source_changed",
                "WorkBuddy configuration changed while waiting for the catalog").with_upstream_not_sent(true));
        }
        Ok(current.access_token)
    });
    let config = LaunchConfig {
        standalone_cli: selection.standalone_cli.clone(),
        turn_idle_timeout: super::retry::execution_policy(state).await?.idle_timeout,
        inline_summary,
        local: local.cloned(),
        shared_pool: selection.shared_model_catalog,
        image_context: (selection.image_generation && !inline_summary).then(|| (state.clone(), input.caller.clone())),
        account_id: selection.route.account_id.clone(),
        source_generation: selection.source_generation.clone(),
        model: selection.route.model.clone(),
        effort: selection.effort.clone(),
        access_token: selection.access_token,
        domestic: selection.domestic,
        antigravity_source: selection.antigravity_source,
        turn_id,
    };
    let (document, turn) = state
        .workbuddy_delegate
        .respond_for_delivery(owner.clone(), turn, config, &input.body, state.stop.clone(), compact, progress,
            retry_token, &mut |usage| input.tracker.capture_usage(&Some(usage)))
        .await.map_err(|mut error| {
            if let Some(platform) = super::acp_runtime::issue(error.code) {
                if let Some(progress) = progress {
                    progress.phase(Phase::Unavailable);
                }
                error.message = super::acp_runtime::message(platform);
            }
            error
        })?;
    if compact {
        input.tracker.complete(200, true, document.get("usage").filter(|value| value.is_object()).cloned(), None).await;
        let headers = HeaderMap::from_iter([(header::CONTENT_TYPE, HeaderValue::from_static("application/json"))]);
        return Ok(downstream_response(StatusCode::OK, &headers, Body::from(document.to_string())));
    }
    let mut document = document;
    if let Some(progress) = progress {
        progress.clear_activity();
        progress.finish_notice().await?;
    } else {
        if let Some(text) = notice {
            document["metadata"]["cockpit_switch"] = json!(text);
        }
    }
    let turn_usage = super::acp_usage::split_response_usage(&mut document);
    let response_id = document.get("id").and_then(Value::as_str).ok_or_else(|| {
        ServiceError::new(
            502,
            "workbuddy_delegate_missing_response_id",
            "The native-delegate response has no server-issued identity",
        )
    })?;
    let mut delivery = state
        .workbuddy_delegate
        .delivery_guard(&owner_scope(input, local), response_id)?;
    if let Some(profile) = local {
        if document["output"].as_array().into_iter().flatten().any(|item| {
            item["type"] == "function_call"
                && protocol::is_codex_reader(item["namespace"].as_str(), item["name"].as_str().unwrap_or_default())
                && item["arguments"].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok())
                    .is_some_and(|args| args["threadId"] == owner.thread_id)
        }) {
            delivery.reading = Activity::new(profile, &owner.thread_id, platform, &selection.route.model);
        }
    }
    let completed = json!({"type":"response.completed","response":document});
    let mut observation = super::events::ResponseObservation::default();
    observation.observe(&completed);
    if !observation.terminal || !observation.succeeded {
        return Err(ServiceError::new(
            502,
            "workbuddy_delegate_incomplete",
            "The native-delegate turn did not produce a completed response",
        ));
    }
    // Progress is streamed while respond() is still pending. Timing only the
    // completed document would measure serialization instead of generation.
    if let Some(first) = progress.and_then(|stream| stream.first_output()) {
        input.tracker.first_response_at(first);
    }
    input.tracker.first_response_event(&completed);
    input
        .tracker
        .record_response_model(&selection.route, &completed);
    // Cached retries retain the public document's real usage, but must not
    // debit that same upstream work a second time in the gateway ledger.
    let usage = state.workbuddy_delegate
        .claim_accounting(&owner_scope(input, local), response_id, turn_usage)?;
    input.tracker.capture_usage(&usage);
    let stream = input
        .body
        .get("stream")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let bytes = if stream {
        Bytes::from(protocol::response_events(&document)?)
    } else {
        Bytes::from(serde_json::to_vec(&document).map_err(|_| {
            ServiceError::new(
                500,
                "workbuddy_response_encoding",
                "Unable to encode the native-delegate response",
            )
        })?)
    };
    let mut guard = input.tracker.defer_downstream();
    let body = Body::from_stream(futures_util::stream::once(async move {
        let _turn = turn;
        delivery.commit().await.map_err(|error| std::io::Error::other(error.message))?;
        guard.success();
        Ok::<_, std::io::Error>(bytes)
    }));
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(if stream {
            "text/event-stream"
        } else {
            "application/json"
        }),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    input.tracker.complete(200, true, usage, None).await;
    Ok(downstream_response(StatusCode::OK, &headers, body))
}

pub(crate) async fn workbuddy_delegate_catalog_for_source(
    source: crate::models::workbuddy::WorkbuddyAccount,
) -> Result<Value, String> {
    workbuddy_delegate_catalog_for_model(source, String::new()).await
}

pub(crate) async fn standalone_workbuddy_catalog(
    cli: Arc<super::workbuddy_cli::Binding>,
    model_id: Option<String>,
) -> Result<Value, String> {
    let (_sender, receiver) = tokio::sync::watch::channel(false);
    let result = runtime::catalog(
        LaunchConfig {
            account_id: cli.member_id.clone(),
            source_generation: cli.generation.clone(),
            standalone_cli: Some(cli.clone()),
            turn_idle_timeout: std::time::Duration::from_secs(300),
            inline_summary: false,
            local: None,
            shared_pool: false,
            image_context: None,
            model: model_id.unwrap_or_default(),
            effort: String::new(),
            access_token: String::new(),
            domestic: true,
            antigravity_source: None,
            turn_id: None,
        },
        super::lifecycle::StopSignal(receiver),
        false,
    ).await;
    match &result {
        Ok(_) => cli.activity.catalog_verified(),
        Err(error) => cli.activity.rejected(error),
    }
    super::workbuddy_cli::credits::notify_login_change(&cli.member_id);
    result.map_err(|error| error.message)
}

pub(crate) async fn workbuddy_delegate_catalog_for_model(
    source: crate::models::workbuddy::WorkbuddyAccount,
    model_id: String,
) -> Result<Value, String> {
    if source
        .enterprise_id
        .as_deref()
        .is_some_and(|id| !id.trim().is_empty())
    {
        return Err("WorkBuddy enterprise sources are not supported until native CLI tenant pinning can be verified".into());
    }
    if source.access_token.trim().is_empty()
        || source
            .expires_at
            .is_some_and(|expiry| expiry <= chrono::Utc::now().timestamp_millis())
        || source.status.as_deref().is_some_and(|s| {
            matches!(
                s,
                "expired" | "reauth_required" | "reauthorization_required"
            )
        })
    {
        return Err("WorkBuddy authorization is unavailable; sign in again".into());
    }
    // Keep the sender alive until catalog() has finished; channel closure is a
    // cancellation signal. This RPC initializes metadata only, never a prompt.
    let (_sender, receiver) = tokio::sync::watch::channel(false);
    runtime::catalog(
        LaunchConfig {
            turn_idle_timeout: std::time::Duration::from_secs(300),
            inline_summary: false,
            local: None,
            shared_pool: false,
            image_context: None,
            account_id: source.id,
            source_generation: "catalog-only".into(),
            standalone_cli: None,
            model: model_id,
            effort: String::new(),
            access_token: source.access_token,
            domestic: true,
            antigravity_source: None,
            turn_id: None,
        },
        super::lifecycle::StopSignal(receiver),
        false,
    )
    .await
    .map_err(|error| if super::acp_runtime::issue(error.code).is_some() {
        error.code.to_owned()
    } else { error.message })
}

pub(crate) async fn antigravity_delegate_catalog(source: crate::models::Account, discover_efforts: bool) -> Result<Value, String> {
    let (_sender, receiver) = tokio::sync::watch::channel(false);
    runtime::catalog(
        LaunchConfig {
            turn_idle_timeout: std::time::Duration::from_secs(300),
            inline_summary: false,
            local: None,
            shared_pool: false,
            image_context: None,
            account_id: source.id.clone(), source_generation: "catalog-only".into(),
            standalone_cli: None,
            model: String::new(), effort: String::new(), access_token: String::new(),
            domestic: false, antigravity_source: Some(source), turn_id: None,
        },
        super::lifecycle::StopSignal(receiver),
        discover_efforts,
    ).await.map_err(|error| error.code.to_owned())
}
