use super::{blocking, Failure};
use crate::commands::{codex_instance as sessions, codex_session_usage as usage};
use crate::modules::automation_protocol::{codex_sessions::UsageQuery, CodexSessionOperation};
use crate::modules::{codex_session_manager, codex_session_usage};
use serde::Serialize;
use serde_json::{json, Value};

fn usage_query(query: UsageQuery) -> codex_session_usage::CodexSessionUsageQuery {
    codex_session_usage::CodexSessionUsageQuery {
        from_timestamp: query.from_timestamp,
        to_timestamp: query.to_timestamp,
        instance_id: query.instance_id,
        model: query.model,
        project_key: query.project_key,
        session_id: query.session_id,
        include_projects: query.include_projects,
    }
}

fn page<T: Serialize>(rows: Vec<T>, offset: usize, limit: usize) -> Value {
    let total = rows.len();
    let end = offset.saturating_add(limit).min(total);
    let next_offset = (end < total).then_some(end);
    let rows: Vec<_> = rows.into_iter().skip(offset).take(limit).collect();
    json!({"rows":rows,"total":total,"nextOffset":next_offset})
}

pub(super) async fn execute(command: CodexSessionOperation) -> Result<Value, Failure> {
    command.validate().map_err(|_| {
        Failure::new(
            "invalid_session_arguments",
            "common.automation.operationFailed",
        )
    })?;
    use CodexSessionOperation::*;
    match command {
        List {
            title_query,
            content_query,
            offset,
            limit,
        } => {
            // The existing list commands perform synchronous filesystem scans.
            let rows = blocking(move || {
                codex_session_manager::list_sessions_across_instances(title_query, content_query)
            })
            .await?;
            Ok(page(rows, offset, limit))
        }
        ListTrash { offset, limit } => {
            let rows =
                blocking(codex_session_manager::list_trashed_sessions_across_instances).await?;
            Ok(page(rows, offset, limit))
        }
        TokenStats { session_ids } => Ok(json!(
            sessions::codex_get_session_token_stats_across_instances(session_ids)
                .await
                .map_err(Failure::host)?
        )),
        Usage { query } => Ok(json!(sessions::codex_query_session_usage(usage_query(
            query
        ))
        .await
        .map_err(Failure::host)?)),
        UsageRequests { query, cursor } => {
            // Both cursor structures are typed; the existing host cursor keeps its fields private.
            let cursor = cursor
                .map(|cursor| serde_json::from_value(json!(cursor)))
                .transpose()
                .map_err(|_| {
                    Failure::new(
                        "invalid_session_cursor",
                        "common.automation.operationFailed",
                    )
                })?;
            Ok(json!(usage::codex_query_session_usage_requests(
                usage_query(query),
                cursor
            )
            .await
            .map_err(Failure::host)?))
        }
        SyncUsage { query, rebuild } => {
            let result =
                sessions::codex_sync_session_usage(Some(rebuild), Some(usage_query(query)))
                    .await
                    .map_err(Failure::host)?;
            // Scan errors may contain upstream text and paths, so expose only the count.
            Ok(json!({"imported":result.imported,"skipped":result.skipped,
                "filesScanned":result.files_scanned,"filesChanged":result.files_changed,
                "deferredFiles":result.deferred_files,"errorCount":result.errors.len(),
                "rebuilt":result.rebuilt,"report":result.report}))
        }
        Trash { session_ids } => {
            let result = blocking(move || {
                codex_session_manager::move_sessions_to_trash_across_instances(session_ids)
            })
            .await?;
            Ok(
                json!({"requestedSessionCount":result.requested_session_count,
                "trashedSessionCount":result.trashed_session_count,
                "trashedInstanceCount":result.trashed_instance_count,
                "runningInstanceCount":result.running_instance_count,
                "officialDeleteFallbackInstanceCount":result.official_delete_fallback_instance_count,
                "metadataRebuildFailedInstanceCount":result.metadata_rebuild_failed_instance_count}),
            )
        }
        Restore { session_ids } => {
            let result = blocking(move || {
                codex_session_manager::restore_sessions_from_trash_across_instances(session_ids)
            })
            .await?;
            Ok(
                json!({"requestedSessionCount":result.requested_session_count,
                "restoredSessionCount":result.restored_session_count,"restoredInstanceCount":result.restored_instance_count}),
            )
        }
        SyncToInstance {
            session_ids,
            target_instance_id,
        } => {
            let result = sessions::codex_sync_sessions_to_instance(session_ids, target_instance_id)
                .await
                .map_err(Failure::host)?;
            Ok(
                json!({"requestedSessionCount":result.requested_session_count,
                "targetInstanceId":result.target_instance_id,"targetInstanceName":result.target_instance_name,
                "syncedSessionCount":result.synced_session_count,"skippedExistingCount":result.skipped_existing_count,
                "missingSessionCount":result.missing_session_count,"running":result.running}),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn listing_fixture_pages_real_session_records_without_losing_locations() {
        let fixture = |id: &str| codex_session_manager::CodexSessionRecord {
            session_id: id.into(),
            title: format!("Fixture {id}"),
            cwd: "C:/fixture".into(),
            project_name: Some("Fixture project".into()),
            updated_at: Some(1),
            location_count: 2,
            locations: vec![
                codex_session_manager::CodexSessionLocation {
                    instance_id: "__default__".into(),
                    instance_name: "Default".into(),
                    running: false,
                },
                codex_session_manager::CodexSessionLocation {
                    instance_id: "second".into(),
                    instance_name: "Second".into(),
                    running: false,
                },
            ],
            session_kind: "conversation".into(),
        };
        let result = page(
            vec![fixture("first"), fixture("second"), fixture("third")],
            1,
            1,
        );
        assert_eq!(result["rows"][0]["sessionId"], "second");
        assert_eq!(result["rows"][0]["locations"].as_array().unwrap().len(), 2);
        assert_eq!(result["nextOffset"], 2);
        assert_eq!(result["total"], 3);
        assert_eq!(
            page(vec![fixture("first")], usize::MAX, 50)["rows"],
            json!([])
        );
        assert_eq!(
            page(vec![fixture("first")], 0, 50)["nextOffset"],
            Value::Null
        );
    }
    #[tokio::test]
    async fn host_rejects_invalid_mutation_before_session_access() {
        for command in [
            CodexSessionOperation::Trash {
                session_ids: vec!["../fixture".into()],
            },
            CodexSessionOperation::Restore {
                session_ids: vec![],
            },
            CodexSessionOperation::SyncToInstance {
                session_ids: vec!["fixture".into()],
                target_instance_id: "C:/private".into(),
            },
        ] {
            let error = execute(command).await.unwrap_err();
            assert_eq!(error.code, "invalid_session_arguments");
        }
    }
}
