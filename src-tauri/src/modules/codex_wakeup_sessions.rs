use super::*;
use crate::modules::{codex_app_injection, config, i18n};
use uuid::Uuid;

pub(super) fn translate(key: &str) -> String {
    i18n::translate(&config::get_user_config().language, key, &[])
}

pub(super) fn thread_label(thread: Uuid) -> String {
    format!(
        "{} · {thread}",
        translate("codex.instances.sessionResume.threadId")
    )
}

// None is the original direct wakeup path. An empty selection in session mode
// must never fall through to a standalone generation.
pub(super) fn validate(task: &CodexWakeupTask) -> Result<&[Uuid], String> {
    if task.use_api_service_pool || task.account_ids.len() != 1 {
        return Err(translate("sessionWakeup.wrongAccount"));
    }
    let ids = task
        .session_ids
        .as_deref()
        .filter(|ids| !ids.is_empty())
        .ok_or_else(|| translate("sessionWakeup.choose"))?;
    if task
        .prompt
        .as_deref()
        .is_none_or(|prompt| prompt.trim().is_empty())
    {
        return Err(translate("codex.instances.sessionResume.promptRequired"));
    }
    Ok(ids)
}

pub(super) async fn run(
    task: &Arc<CodexWakeupTask>,
    thread: Uuid,
    run_id: &str,
    context: &TaskRunContext,
    prompt: &str,
    execution: &CodexWakeupExecutionConfig,
    cancel: Option<&Arc<AtomicBool>>,
) -> CodexWakeupHistoryItem {
    let account_id = &task.account_ids[0];
    let started = std::time::Instant::now();
    let automatic = context.trigger_type != "manual_task";
    let authorize = async {
        if is_scope_cancelled(cancel) {
            return false;
        }
        let current = Arc::clone(task);
        let allowed =
            run_state_task(move || task_state::session_dispatch_current(&current, automatic)).await;
        match allowed {
            Ok(ok) => ok && !is_scope_cancelled(cancel),
            Err(error) => {
                logger::log_warn(&format!("[CodexWakeup] Verify scheduled session: {error}"));
                false
            }
        }
    };
    let result = codex_app_injection::wakeup::send(
        account_id,
        thread,
        prompt,
        execution.model.as_deref(),
        execution.model_reasoning_effort.as_deref(),
        authorize,
    )
    .await;
    let id = account_id.clone();
    let email = run_state_task(move || Ok(codex_account::load_account(&id).map(|a| a.email)))
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| account_id.clone());
    let mut record = create_failure_record(
        run_id,
        &context.trigger_type,
        context.task_id.as_deref(),
        context.task_name.as_deref(),
        account_id,
        email,
        Some(thread_label(thread)),
        Some(prompt.to_owned()),
        execution,
        result.err().map(translate).unwrap_or_default(),
        None,
    );
    if result.is_ok() {
        record.success = true;
        record.error = None;
        record.reply = Some(translate("codex.desktopResume.started"));
    }
    record.duration_ms = Some(started.elapsed().as_millis() as u64);
    record
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task() -> CodexWakeupTask {
        serde_json::from_value(serde_json::json!({
            "id": "test", "name": "desktop", "enabled": true, "accountIds":["a"],
            "prompt":"continue","schedule":{"kind":"daily","dailyTime":"13:00","weeklyDays":[]},
            "createdAt":1000,"updatedAt":1000
        }))
        .unwrap()
    }

    #[test]
    fn preserves_the_old_direct_path_and_deduplicates_threads_in_selection_order() {
        let mut old = task();
        assert!(normalize_task(&old).session_ids.is_none());
        assert!(serde_json::to_value(&old)
            .unwrap()
            .get("sessionIds")
            .is_none());
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        old.session_ids = Some(vec![a, b, a]);
        let normalized = normalize_task(&old);
        assert_eq!(validate(&normalized).unwrap(), &[a, b]);
        let reloaded: CodexWakeupTask =
            serde_json::from_value(serde_json::to_value(&normalized).unwrap()).unwrap();
        assert_eq!(reloaded.session_ids, normalized.session_ids);
    }

    #[test]
    fn session_targets_never_become_empty_direct_pool_or_multi_account_requests() {
        let mut item = task();
        item.session_ids = Some(vec![]);
        assert!(validate(&item).is_err());
        item.session_ids = Some(vec![Uuid::new_v4()]);
        assert!(validate(&item).is_ok());
        item.use_api_service_pool = true;
        assert!(validate(&item).is_err());
        item.use_api_service_pool = false;
        item.account_ids.push("b".into());
        assert!(validate(&item).is_err());
        item.account_ids.pop();
        item.prompt = Some(" ".into());
        assert!(validate(&item).is_err());
    }
}
