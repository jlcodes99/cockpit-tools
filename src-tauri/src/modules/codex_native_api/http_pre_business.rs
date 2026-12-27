//! Continue recovery after exposing only bounded Responses control metadata.
use crate::modules::codex_native_api::deadline::Deadline;
use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) async fn recover(
    state: &Arc<AppState>,
    prepared: &mut Prepared,
    tracker: &mut RequestTracker,
    fence: &mut super::super::bootstrap::Fence,
    frame: &SseFrame,
    previous_wait: Option<std::time::Duration>,
    policy: &ExecutionPolicy,
    deadline: Deadline,
    streaming: bool,
) -> Result<Option<HttpResponseStream>, ServiceError> {
    let original = frame.identity_event.as_ref().or(frame.value.as_ref());
    let mut status_503_or_overload = false;
    let mut event_status = None;
    if let Some(event) = original {
        if matches!(super::super::events::response_terminal_kind(event),
            Some("error" | "response.failed" | "response.incomplete"))
        {
            super::super::diagnostics::trace_audio_error(
                tracker, "sse_stream", event, previous_wait, Some(fence.active()),
            );
        }
        if let Some(code) = super::super::quota_exhaustion::code(event) {
            let wait = previous_wait.max(super::super::events::retry_after_event(event));
            super::super::quota_exhaustion::record(state, tracker, &prepared.route, code, 429, wait, deadline).await?;
        }
        if super::super::overload::event(event) { tracker.observe_overload(); }
        if !fence.active() { tracker.overload.recovered(); }
        let overloaded = ["/error/code", "/response/error/code", "/code"].iter()
            .any(|path| event.pointer(path).and_then(Value::as_str) == Some("server_is_overloaded"))
            || super::super::overload::event(event);
        status_503_or_overload = overloaded
            || super::super::bootstrap::rejection(event).is_some_and(|(status, _)| status == 503);
        if status_503_or_overload {
            event_status = super::super::upstream_errors::explicit_error_status(event);
            tracing::info!(target: "codex_api",
                event_status,
                retry_after_ms_hint = super::super::overload::diagnostics::event_hint_ms(event),
                "[NativeAPI][recovery] request_id={} transport=sse fence_active={} pre_execution={} switch_allowed={} rebuild_available={}",
                tracker.diagnostic_request_id(), fence.active(), super::super::bootstrap::pre_execution(event),
                fence.active() && super::super::retry::can_switch_account(prepared), prepared.rebuild_plan.is_some());
        }
    }
    let fence_was_active = fence.active();
    let Some((status, _)) = fence.observe(
        original,
        frame.bytes.len(),
        super::super::grok_errors::applies(&prepared.route),
    ) else {
        if status_503_or_overload {
            let reason = if !fence_was_active {
                "fence_inactive"
            } else if original.is_some_and(super::super::bootstrap::handshake) {
                "handshake_frame"
            } else if original.is_some_and(|event| !super::super::bootstrap::pre_execution(event)) {
                "execution_observed"
            } else {
                "unrecognized_rejection"
            };
            tracing::info!(
                target: "codex_api",
                event_status,
                "[NativeAPI][recovery] request_id={} transport=sse early_exit_reason={}",
                tracker.diagnostic_request_id(),
                reason
            );
        }
        return Ok(None);
    };
    let event = original.expect("rejection has an event");
    let mut error = super::super::output_error::event_failure(event, status);
    error.retry_after = previous_wait.max(error.retry_after);
    if !super::super::retry::recover_before_output(
        state,
        prepared,
        tracker,
        event,
        status,
        previous_wait,
        policy,
        deadline,
    )
    .await?
    {
        return Ok(None);
    }
    let attempts = tracker.upstream_attempt_count();
    let deadline = tracker.overload.deadline(deadline);
    let remaining = super::super::retry::remaining_credential_policy(prepared, tracker, policy);
    let mut opened = match open_response_stream(
        state, prepared, prepared.compact, streaming, tracker, &remaining, deadline,
    )
    .await
    {
        Ok(opened) => opened,
        Err(failure)
            if !state.stop.stopped()
                && tokio::time::Instant::now() < deadline
                && tracker.upstream_attempt_count() == attempts =>
        {
            tracing::info!(
                target: "codex_api",
                "[NativeAPI][recovery] request_id={} status={} early_exit_reason=reopen_unsent_fallback code={} fallback_status={}",
                tracker.diagnostic_request_id(),
                status,
                failure.code,
                failure.status
            );
            return Err(error);
        }
        Err(failure) => {
            tracing::info!(
                target: "codex_api",
                "[NativeAPI][recovery] request_id={} status={} early_exit_reason=reopen_failed code={} fallback_status={}",
                tracker.diagnostic_request_id(),
                status,
                failure.code,
                failure.status
            );
            return Err(failure);
        }
    };
    if opened.status.is_success() && !opened.is_sse {
        let bytes = read_bounded(state, opened.bytes, tracker, policy, deadline).await?;
        let mut response: Value = serde_json::from_slice(&bytes).map_err(|_| {
            ServiceError::new(
                502,
                "invalid_upstream_response",
                "Upstream did not return a valid Responses object",
            )
        })?;
        if super::super::upstream_errors::chat_failure(&response, 502).is_some() {
            return Err(super::super::output_error::event_failure(&response, 502));
        }
        if response.get("status").and_then(Value::as_str) != Some("completed")
            || !response
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| !id.is_empty())
            || !response.get("output").is_some_and(Value::is_array)
        {
            return Err(ServiceError::new(
                502,
                "invalid_upstream_response",
                "Upstream did not return a completed Responses object",
            ));
        }
        super::super::output_usage::normalize_usage_details(&mut response);
        let event = serde_json::json!({"type":"response.completed","response":response});
        let bytes = super::super::output_error::event_sse(&event);
        opened.bytes = stream::once(async move { Ok(bytes) }).boxed();
        opened.is_sse = true;
        opened.headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/event-stream"),
        );
    }
    if !opened.status.is_success() {
        let status = if opened.status.is_success() {
            502
        } else {
            opened.status.as_u16()
        };
        let header_wait = retry_after_headers(&opened.headers);
        let bytes = read_bounded(state, opened.bytes, tracker, policy, deadline).await?;
        let value = serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null);
        tracker.capture_upstream_error(status, &value);
        let error_value = super::super::diagnostics::error_object(&value).clone();
        let (message, scope) =
            super::super::diagnostics::upstream_error_metadata_status(status, &value);
        return Err(ServiceError::new(
            status,
            "upstream_http_error",
            message.unwrap_or_else(|| "Upstream rejected the recovery request".into()),
        )
        .with_retry_after(header_wait.max(super::super::events::retry_after_event(&value)))
        .with_error_details(error_value)
        .with_credential_scope(scope));
    }
    *fence = super::super::bootstrap::Fence::new(
        !prepared.route.chatgpt_plan || policy.continuous_overload_retry,
    );
    Ok(Some(opened))
}
