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

impl Registry {
    pub(super) async fn continue_turn(
        self: &Arc<Self>,
        owner: Owner,
        config: &LaunchConfig,
        body: &Value,
        stop: StopSignal,
        compact: bool,
        progress: Option<&Progress>,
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
        if !new_intent(&saved, &items, config.turn_id.as_deref())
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
