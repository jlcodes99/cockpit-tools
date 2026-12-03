use super::{app, check_id, check_ids, Failure};
use crate::commands::{codex, wakeup};
use crate::modules::{
    automation_protocol::wakeup::{WakeupOperation, WakeupPlatform},
    codex_wakeup, wakeup as runtime, wakeup_scheduler,
};
use serde_json::{json, Value};

fn codex_record(record: codex_wakeup::CodexWakeupHistoryItem) -> Value {
    json!({"id":record.id,"runId":record.run_id,"timestamp":record.timestamp,
        "triggerType":record.trigger_type,"taskId":record.task_id,"taskName":record.task_name,
        "accountId":record.account_id,"accountEmail":record.account_email,
        "success":record.success,"httpStatus":record.http_status,"model":record.model,
        "durationMs":record.duration_ms,"quotaBefore":record.quota_before,"quotaAfter":record.quota_after})
}
fn batch(result: codex_wakeup::CodexWakeupBatchResult) -> Value {
    json!({"runId":result.run_id,"successCount":result.success_count,"failureCount":result.failure_count,
        "records":result.records.into_iter().map(codex_record).collect::<Vec<_>>()})
}

pub(super) async fn execute(command: WakeupOperation) -> Result<Value, Failure> {
    command.validate().map_err(|_| {
        Failure::new(
            "invalid_wakeup_arguments",
            "common.automation.operationFailed",
        )
    })?;
    use WakeupOperation::*;
    use WakeupPlatform::{Antigravity, Codex};
    match command {
        State { platform } => {
            let mut state = match platform {
                Antigravity => json!(wakeup::wakeup_load_state().await.map_err(Failure::host)?),
                Codex => json!(codex::codex_wakeup_get_state()
                    .await
                    .map_err(Failure::host)?),
            };
            // Native tasks may retain raw provider failure diagnostics.
            if let Some(tasks) = state["tasks"].as_array_mut() {
                for task in tasks {
                    if let Some(object) = task.as_object_mut() {
                        object.remove("lastMessage");
                    }
                }
            }
            Ok(state)
        }
        SaveState {
            platform,
            state,
            expected_rules_revision,
        } => match platform {
            Antigravity => {
                let tasks: Vec<wakeup_scheduler::WakeupTaskInput> =
                    serde_json::from_value(state["tasks"].clone()).map_err(|_| {
                        Failure::new("invalid_wakeup_tasks", "common.automation.operationFailed")
                    })?;
                for task in &tasks {
                    check_id(&task.id)?;
                    for id in &task.schedule.selected_accounts {
                        check_id(id)?;
                    }
                }
                let result = wakeup::wakeup_sync_state(
                    app()?,
                    state["enabled"].as_bool().unwrap(),
                    tasks,
                    Some(false),
                    expected_rules_revision,
                )
                .await
                .map_err(Failure::host)?;
                Ok(json!(result))
            }
            Codex => {
                let state: codex_wakeup::CodexWakeupState =
                    serde_json::from_value(state).map_err(|_| {
                        Failure::new("invalid_wakeup_tasks", "common.automation.operationFailed")
                    })?;
                for task in &state.tasks {
                    check_id(&task.id)?;
                    for id in &task.account_ids {
                        check_id(id)?;
                    }
                }
                let result = codex::codex_wakeup_save_state(
                    state.enabled,
                    state.tasks,
                    state.model_presets,
                    state.model_preset_migrations,
                )
                .await
                .map_err(Failure::host)?;
                let mut result = json!(result);
                if let Some(tasks) = result["tasks"].as_array_mut() {
                    for task in tasks {
                        if let Some(o) = task.as_object_mut() {
                            o.remove("lastMessage");
                        }
                    }
                }
                Ok(result)
            }
        },
        History { platform, retry } => match platform {
            Antigravity => {
                let history = wakeup::wakeup_load_history(Some(retry))
                    .await
                    .map_err(Failure::host)?;
                let complete = history.is_complete();
                let records:Vec<_>=history.records.into_iter().map(|r|json!({"id":r.id,"timestamp":r.timestamp,"triggerType":r.trigger_type,"triggerSource":r.trigger_source,"taskName":r.task_name,"accountEmail":r.account_email,"modelId":r.model_id,"success":r.success,"status":r.status,"duration":r.duration})).collect();
                Ok(json!({"records":records,"complete":complete}))
            }
            Codex => {
                let history = codex::codex_wakeup_load_history(Some(retry))
                    .await
                    .map_err(Failure::host)?;
                let complete = history.is_complete();
                Ok(
                    json!({"records":history.records.into_iter().map(codex_record).collect::<Vec<_>>(),"complete":complete}),
                )
            }
        },
        ClearHistory { platform } => {
            match platform {
                Antigravity => wakeup::wakeup_clear_history().await,
                Codex => codex::codex_wakeup_clear_history().await,
            }
            .map_err(Failure::host)?;
            Ok(json!({"cleared":true}))
        }
        RunEnabled { platform } => {
            let started = match platform {
                Antigravity => {
                    wakeup::wakeup_run_enabled_tasks(app()?, Some("manual".into())).await
                }
                Codex => codex::codex_wakeup_run_enabled_tasks(app()?, Some("manual".into())).await,
            }
            .map_err(Failure::host)?;
            Ok(json!({"started":started}))
        }
        CodexRunTask { task_id, run_id } => {
            check_id(&task_id)?;
            if let Some(id) = &run_id {
                check_id(id)?;
            }
            Ok(batch(
                Box::pin(codex::codex_wakeup_run_task(app()?, task_id, run_id))
                    .await
                    .map_err(Failure::host)?,
            ))
        }
        AntigravityTrigger {
            account_id,
            model,
            prompt,
            max_output_tokens,
            cancel_scope_id,
            transport_mode,
        } => {
            check_id(&account_id)?;
            if let Some(id) = &cancel_scope_id {
                check_id(id)?;
            }
            let mode = transport_mode
                .map(|v| serde_json::from_value(json!(v)))
                .transpose()
                .map_err(|_| {
                    Failure::new("invalid_transport", "common.automation.operationFailed")
                })?;
            let result = Box::pin(wakeup::trigger_wakeup(
                account_id,
                model,
                prompt,
                max_output_tokens,
                cancel_scope_id,
                mode,
            ))
            .await
            .map_err(Failure::host)?;
            Ok(
                json!({"promptTokens":result.prompt_tokens,"completionTokens":result.completion_tokens,"totalTokens":result.total_tokens,"durationMs":result.duration_ms}),
            )
        }
        CodexTrigger {
            account_ids,
            prompt,
            model,
            model_reasoning_effort,
            run_id,
            cancel_scope_id,
        } => {
            check_ids(&account_ids)?;
            for id in [run_id.as_ref(), cancel_scope_id.as_ref()]
                .into_iter()
                .flatten()
            {
                check_id(id)?;
            }
            Ok(batch(
                Box::pin(codex::codex_wakeup_test(
                    app()?,
                    account_ids,
                    prompt,
                    model,
                    None,
                    model_reasoning_effort,
                    run_id,
                    cancel_scope_id,
                ))
                .await
                .map_err(Failure::host)?,
            ))
        }
        CancelScope { platform, scope_id } => {
            match platform {
                Antigravity => runtime::cancel_wakeup_scope(&scope_id),
                Codex => codex::codex_wakeup_cancel_scope(scope_id),
            }
            .map_err(Failure::host)?;
            Ok(json!({"cancelled":true}))
        }
        ReleaseScope { platform, scope_id } => {
            match platform {
                Antigravity => runtime::release_wakeup_scope(&scope_id),
                Codex => codex::codex_wakeup_release_scope(scope_id),
            }
            .map_err(Failure::host)?;
            Ok(json!({"released":true}))
        }
        Models {} => Ok(json!(wakeup::fetch_available_models()
            .await
            .map_err(Failure::host)?)),
        ValidateCrontab { expression } => {
            wakeup::wakeup_validate_crontab(expression).map_err(Failure::host)?;
            Ok(json!({"valid":true}))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wakeup_history_omits_provider_diagnostics_and_conversation_content() {
        let record: codex_wakeup::CodexWakeupHistoryItem = serde_json::from_value(json!({
            "id":"history-1","runId":"run-1","timestamp":100,
            "triggerType":"manual_task","accountId":"account-1","accountEmail":"fixture@example.test",
            "success":false,"error":"Bearer fixture-secret","quotaRefreshError":"fixture-secret",
            "prompt":"private conversation","reply":"private reply","accountContextText":"fixture-secret"
        })).unwrap();
        let projected = codex_record(record);
        assert_eq!(projected["accountId"], "account-1");
        assert_eq!(projected["success"], false);
        let text = projected.to_string();
        assert!(!text.contains("fixture-secret"));
        assert!(!text.contains("private"));
    }

    #[test]
    fn native_scheduler_types_accept_supported_task_contracts() {
        let task: wakeup_scheduler::WakeupTaskInput = serde_json::from_value(json!({
            "id":"task-1","name":"Scheduled wakeup","enabled":false,"createdAt":100,
            "schedule":{"repeatMode":"daily","selectedModels":["model-1"],"selectedAccounts":["account-1"],
                "dailyTimes":["09:00"],"transportMode":"acp"}
        })).unwrap();
        assert_eq!(task.schedule.selected_accounts, ["account-1"]);
        let state: codex_wakeup::CodexWakeupState = serde_json::from_value(json!({
            "enabled":false,"tasks":[{"id":"task-2","name":"Codex wakeup","enabled":false,
                "accountIds":["account-2"],"schedule":{"kind":"daily","dailyTime":"09:00"},
                "createdAt":100,"updatedAt":100}]
        }))
        .unwrap();
        assert_eq!(state.tasks[0].account_ids, ["account-2"]);
    }
}
