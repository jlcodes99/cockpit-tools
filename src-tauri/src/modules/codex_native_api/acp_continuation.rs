//! One continuation decision for both ACP drivers and both gateway modes.
//! Never turn an unverified tool result into a prompt, or replay a published turn.
use super::*;

pub(super) fn independent_message(items: &[Value]) -> bool {
    tool_follow_up(items).is_none()
        && (protocol::user_delta(items) || protocol::recovery_turn(items).is_some())
}

pub(super) fn new_intent(saved: &Checkpoint, items: &[Value], turn: Option<&str>) -> bool {
    if !independent_message(items) {
        return false;
    }
    if !saved.incomplete {
        return true;
    }
    if saved.tool_step.is_some() && acp_prompt::is_replacement(items) {
        return true;
    }
    if !repeats_interrupted_turn(saved, items, turn) {
        return true;
    }
    // Steering may retain the turn ID. Never resubmit the interrupted instruction.
    saved.tool_step.is_some()
        && saved.active_turn.as_ref().is_some_and(|active| {
            protocol::current_user_index(items)
                .is_some_and(|i| digest(&semantic(&items[i])) != active.user_digest)
        })
}

// Codex can cancel an in-flight prompt to append a parent agent's message
// without changing the turn ID. Only accept one new instruction after the
// exact interrupted history. Missing or changed receipts must never qualify.
pub(super) fn appended_agent_message(
    saved: &Checkpoint,
    items: &[Value],
    body: &Value,
    config: &LaunchConfig,
) -> bool {
    let Some(active) = &saved.active_turn else {
        return false;
    };
    if !saved.incomplete
        || saved.tool_step.is_some()
        || saved.account_id != config.account_id
        || saved.source_generation != config.source_generation
        || active.id.is_none()
        || active.id != config.turn_id
        || !body["previous_response_id"].is_null()
        || protocol::recovery_turn(items).is_none()
    {
        return false;
    }

    // A tool result immediately before this message can already belong to
    // saved.history. Unlike new_intent, we verify the entire prefix below,
    // so a new or changed receipt still cannot become a prompt.
    // input_items normalizes agent_message to a user message. Check the wire
    // type too, so an ordinary retry cannot take this recovery path.
    let Some(raw) = body["input"].as_array().and_then(|input| {
        input.iter().rev().find(|v| {
            v["type"] == "agent_message"
                || !matches!(v["role"].as_str(), Some("developer" | "system"))
        })
    }) else {
        return false;
    };
    let Some(i) = protocol::current_user_index(items) else {
        return false;
    };
    if raw["type"] != "agent_message"
        || raw["content"] != items[i]["content"]
        || !protocol::message_text(&items[i])
            .is_ok_and(|parts| parts.iter().any(|s| !s.trim().is_empty()))
    {
        return false;
    }
    let message = history_item(&semantic(&items[i]));
    let mut prefix = items[..i].iter().filter(|item| !display_only(item));
    saved.history.iter().any(|hash| *hash == active.user_digest)
        && !saved.history.contains(&message)
        && saved.history.iter().all(|hash| {
            prefix
                .next()
                .is_some_and(|item| history_item(&semantic(item)) == *hash)
        })
        && prefix.all(|item| {
            item.get("type").is_none_or(|kind| kind == "message")
                && matches!(item["role"].as_str(), Some("developer" | "system"))
                && item.get("call_id").is_none()
        })
}

impl Registry {
    pub(super) async fn continue_turn(
        self: &Arc<Self>,
        owner: Owner,
        config: &mut LaunchConfig,
        body: &Value,
        stop: StopSignal,
        compact: bool,
        progress: Option<&Progress>,
        retry_token: futures_util::future::BoxFuture<'_, Result<String, ServiceError>>,
        active: &mut Option<Arc<Actor>>,
    ) -> Result<Value, ServiceError> {
        let result = Box::pin(self.respond_once(
            owner.clone(),
            config,
            body,
            stop.clone(),
            compact,
            progress,
            false,
            active,
        ))
        .await;
        let Err(failure) = &result else { return result };
        if compact || stop.stopped() || progress.is_some_and(Progress::started) {
            return result;
        }
        // A cold CLI may have returned only a temporary catalog. Keep the
        // turn gate and the original account; retry once, never recursively.
        if failure.code == catalog_selection::FETCH_FAILED
            && failure.upstream_not_sent
            && active.is_none()
            && config.antigravity_source.is_none()
            && config.standalone_cli.is_none()
            && !config.inline_summary
            && body["previous_response_id"].is_null()
            && independent_message(&protocol::input_items(body)?)
            && owner_entry(&self.index.lock().unwrap_or_else(|e| e.into_inner()), &owner).is_none()
        {
            let Some(delay) = failure.retry_after else { return result };
            if let Some(p) = progress {
                p.phase(Phase::Waiting);
            }
            tracing::info!(target: "codex_api", delay_ms = delay.as_millis() as u64,
                "[NativeAPI][workbuddy] catalog=cooldown_before_retry");
            let mut shutdown = stop.clone();
            tokio::select! {
                biased;
                _ = shutdown.wait() => return Err(super::super::lifecycle::stopping_error()),
                _ = tokio::time::sleep(delay) => {}
            }
            config.access_token = tokio::select! {
                biased;
                _ = shutdown.wait() => return Err(super::super::lifecycle::stopping_error()),
                token = retry_token => token?,
            };
            return Box::pin(self.respond_once(
                owner, config, body, stop, false, progress, false, active,
            ))
            .await;
        }
        let lost_connection = matches!(
            failure.code,
            "workbuddy_prompt_failed"
                | "antigravity_acp_prompt_failed"
                | "workbuddy_conversation_expired"
        ) || is_terminal_failure(failure.code);
        if !lost_connection
            && !matches!(
                failure.code,
                "workbuddy_continuation_conflict"
                    | "workbuddy_tools_pending"
                    | "workbuddy_acp_turn_interrupted"
                    | "antigravity_acp_turn_interrupted"
                    | "acp_compaction_context_invalid"
                    | "acp_session_not_found"
                    | "acp_resume_unavailable"
                    | "acp_model_changed"
                    | "acp_compaction_failed"
            )
        {
            return result;
        }
        let ag = config.antigravity_source.is_some();
        let files = self.files_for(&owner, ag, config.local.as_ref()).await?;
        let Some(saved) = files.read().await? else {
            return result;
        };
        if super::super::workbuddy_cli::crossing(&saved.source_generation, &config.source_generation) {
            return Err(super::super::workbuddy_cli::source_changed());
        }
        // A bearer refresh may reuse a verified source, a tenant change may not.
        // In particular a response ID from the old tenant is not a fresh request.
        let other_source = saved.account_id == config.account_id
            && saved.source_generation != config.source_generation
            && !legacy_workbuddy_scope(&saved.source_generation, &config.source_generation);
        if other_source && body["previous_response_id"].is_string() {
            return Err(error(
                403,
                "acp_source_mismatch",
                "This response belongs to another ACP source",
            ));
        }
        // The final receipt can outlive its RPC. Only a validated batch may be
        // restored as historical output. Never send those commands again.
        if lost_connection && matches!(validate_checkpoint(&saved, body, ag), Ok(Some(_))) {
            if let Some(p) = progress {
                p.phase(Phase::Resuming);
            }
            return Box::pin(self.respond_once(owner, config, body, stop, false, progress, false, active))
                .await;
        }
        // A prompt may already have performed work. Transport failures after
        // dispatch cannot be retried as a new command on that evidence alone.
        if lost_connection && failure.code != "workbuddy_conversation_expired" {
            return result;
        }
        // A compactor can trim a prefix of the transcript. Do not deliver
        // mismatched receipts to the old process. Summarize only messages
        // from this request, with no tools or previous response attached.
        if config.inline_summary && failure.code == "workbuddy_continuation_conflict"
            && saved.account_id == config.account_id && !other_source
            && body["tool_choice"] == "none"
        {
            let pending = saved.tool_step.as_ref().map_or(&[][..], |step| step.calls.as_slice());
            if let Some(history) = super::super::acp_completed_history::messages(body, pending) {
                let mut request = body.clone();
                request["input"] = Value::Array(history);
                if let Some(p) = progress { p.phase(Phase::Rebuilding); }
                return Box::pin(self.respond_once(owner, config, &request, stop, false, progress, true, active)).await;
            }
        }
        let items = protocol::input_items(body)?;
        let steering = matches!(
            failure.code,
            "workbuddy_acp_turn_interrupted" | "antigravity_acp_turn_interrupted"
        ) && appended_agent_message(&saved, &items, body, config);
        if !(steering || new_intent(&saved, &items, config.turn_id.as_deref()))
            || (saved.account_id != config.account_id
                && !(config.shared_pool || config.local.is_some()))
        {
            return result;
        }
        if let Some(p) = progress {
            p.phase(Phase::Rebuilding);
        }
        // Do not delete the old checkpoint or copy remote session state. A short
        // request can use verified history from the same source as background.
        let mut request = body.clone();
        if let Some(obj) = request.as_object_mut() {
            obj.remove("previous_response_id");
        }
        Box::pin(self.respond_once(owner, config, &request, stop, false, progress, true, active)).await
    }
}
