use super::Failure;
use crate::commands::codex as native;
use crate::models::codex_local_access::{
    CodexLocalAccessCollection, CodexLocalAccessQuotaFloors, CodexLocalAccessState,
};
use crate::modules::automation_protocol::CodexGatewayOperation;
use serde_json::{json, Value};

fn settings(collection: &CodexLocalAccessCollection) -> Value {
    // The collection also owns bearer keys and proxy URLs. Project only settings
    // required by these management operations.
    json!({
        "enabled":collection.enabled,"port":collection.port,
        "gatewayMode":collection.gateway_mode,"accessScope":collection.access_scope,
        "routingStrategy":collection.routing_strategy,
        "accountIds":collection.account_ids,"pausedAccountIds":collection.paused_account_ids,
        "accountQuotaFloors":collection.account_quota_floors,
        "sessionAffinity":collection.session_affinity,
        "maxAccountConcurrency":collection.max_account_concurrency,
        "boundOauthAccountId":collection.bound_oauth_account_id,
    })
}

fn state(state: CodexLocalAccessState) -> Value {
    json!({
        "running":state.running,"recovering":state.recovering,
        "preparing":state.preparing,"refreshingAccounts":state.refreshing_accounts,
        "memberCount":state.member_count,"members":state.service_members,
        "modelIds":state.model_ids,"hasError":state.last_error.is_some(),
        "settings":state.collection.as_ref().map(settings),
        "totals":state.stats.totals,
    })
}

pub(super) async fn execute(command: CodexGatewayOperation) -> Result<Value, Failure> {
    command.validate().map_err(|_| {
        Failure::new(
            "invalid_gateway_arguments",
            "common.automation.operationFailed",
        )
    })?;
    use CodexGatewayOperation::*;
    match command {
        RequestLogs {
            start_at,
            end_at,
            page,
            page_size,
            account_id,
            model_query,
            success,
        } => {
            let page = native::codex_local_access_query_request_logs(
                page,
                page_size,
                None,
                Some(start_at),
                Some(end_at),
                model_query,
                None,
                None,
                account_id,
                None,
                None,
                None,
                None,
                None,
                None,
                success,
                None,
                None,
                None,
                None,
                None,
            )
            .await
            .map_err(Failure::host)?;
            Ok(
                json!({"total":page.total,"page":page.page,"pageSize":page.page_size,"totalPages":page.total_pages,
                "events":page.events.iter().map(request_metadata).collect::<Vec<_>>()}),
            )
        }
        RecoverAccounts { account_ids } => native::codex_local_access_recover_accounts(account_ids)
            .await
            .map(state)
            .map_err(Failure::host),
        Status {} => native::codex_local_access_get_state()
            .await
            .map(state)
            .map_err(Failure::host),
        Stats { start_at, end_at } => {
            let stats = native::codex_local_access_query_stats(start_at, end_at)
                .await
                .map_err(Failure::host)?;
            // Structured usage stats contain counts, IDs and timestamps, with no
            // request bodies, provider diagnostics or API key values.
            Ok(json!({"since":stats.since,"updatedAt":stats.updated_at,
                "totals":stats.totals,
                "accounts":stats.accounts.into_iter().map(|row| json!({"accountId":row.account_id,"usage":row.usage,"updatedAt":row.updated_at})).collect::<Vec<_>>(),
                "models":stats.models,"apiKeys":stats.api_keys.into_iter().map(|row| json!({"apiKeyId":row.api_key_id,"usage":row.usage,"updatedAt":row.updated_at})).collect::<Vec<_>>(),
                "trend":stats.trend,"trendHourly":stats.trend_hourly}))
        }
        SetEnabled { enabled } => native::codex_local_access_set_enabled(enabled)
            .await
            .map(state)
            .map_err(Failure::host),
        SetPort { port } => native::codex_local_access_update_port(port)
            .await
            .map(state)
            .map_err(Failure::host),
        SetRouting { strategy } => {
            let strategy = serde_json::from_value(json!(strategy)).map_err(|_| {
                Failure::new(
                    "invalid_gateway_arguments",
                    "common.automation.operationFailed",
                )
            })?;
            native::codex_local_access_update_routing_strategy(strategy)
                .await
                .map(state)
                .map_err(Failure::host)
        }
        SetAccountQuotaFloor {
            account_id,
            hourly_percent,
            weekly_percent,
        } => native::codex_local_access_update_account_quota_floor(
            account_id,
            CodexLocalAccessQuotaFloors {
                hourly_percent,
                weekly_percent,
            },
        )
        .await
        .map(state)
        .map_err(Failure::host),
        Instances {} => {
            let gateways = native::codex_list_instance_gateways()
                .await
                .map_err(Failure::host)?;
            Ok(json!(gateways
                .into_iter()
                .map(|g| json!({
                    "id":g.id,"instanceId":g.instance_id,"kind":g.kind,
                    "isDefault":g.is_default,"accountId":g.account_id,"port":g.port,
                    "status":g.status,"managed":g.managed,"hasError":g.last_error.is_some(),
                }))
                .collect::<Vec<_>>()))
        }
        StopInstance { instance_id, kind } => {
            native::codex_stop_instance_gateway(instance_id, kind)
                .await
                .map_err(Failure::host)?;
            Ok(json!({"stopped":true}))
        }
        RestartInstance { instance_id, kind } => {
            native::codex_restart_instance_gateway(instance_id, kind)
                .await
                .map_err(Failure::host)?;
            Ok(json!({"restarted":true}))
        }
    }
}

fn request_metadata(
    event: &crate::models::codex_local_access::CodexLocalAccessUsageEvent,
) -> Value {
    json!({
        "timestamp":event.timestamp,"requestId":event.request_id,"accountId":event.account_id,
        "apiKeyId":event.api_key_id,"instanceId":event.client_instance_id,"modelId":event.model_id,
        "requestKind":event.request_kind,"gatewayMode":event.gateway_mode,
        "success":event.success,"httpStatus":event.http_status,"latencyMs":event.latency_ms,
        "firstResponseMs":event.first_response_ms,"outputGenerationMs":event.output_generation_ms,
        "inputTokens":event.input_tokens,"outputTokens":event.output_tokens,
        "totalTokens":event.total_tokens,"cachedTokens":event.cached_tokens,
        "reasoningTokens":event.reasoning_tokens,"tokenBreakdown":event.token_breakdown,
        "estimatedCostUsd":event.estimated_cost_usd,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_metadata_omits_provider_messages_labels_and_route_names() {
        let event = crate::models::codex_local_access::CodexLocalAccessUsageEvent {
            request_id: "request".into(),
            error_message: "provider-secret".into(),
            email: "private-email".into(),
            api_key_label: "secret-label".into(),
            input_tokens: 30,
            ..Default::default()
        };
        let view = request_metadata(&event);
        assert_eq!(view["inputTokens"], 30);
        for secret in ["provider-secret", "private-email", "secret-label"] {
            assert!(!view.to_string().contains(secret));
        }
    }
    #[test]
    fn gateway_settings_exclude_actual_secrets() {
        let collection: CodexLocalAccessCollection = serde_json::from_value(json!({
            "enabled":false,"port":8317,"apiKey":"secret-bearer",
            "apiKeys":[{"id":"key-id","label":"secret-label","key":"named-secret"}],
            "upstreamProxyUrl":"http://user:proxy-secret@localhost",
            "accountIds":["saved"],"createdAt":1,"updatedAt":2,
        }))
        .unwrap();
        let projection = settings(&collection);
        assert_eq!(projection["accountIds"], json!(["saved"]));
        assert_eq!(projection["port"], 8317);
        let text = projection.to_string();
        for secret in [
            "secret-bearer",
            "named-secret",
            "proxy-secret",
            "secret-label",
        ] {
            assert!(!text.contains(secret));
        }
        assert!(projection.get("apiKey").is_none());
    }
}
