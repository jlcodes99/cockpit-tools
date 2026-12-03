use super::{check_id, Failure};
use crate::commands::codex;
use crate::modules::{
    automation_protocol::CodexResetOperation, codex_quota, codex_reset_automation,
};
use serde_json::{json, Value};

fn reset_failure(error: String) -> Failure {
    let key = match error.as_str() {
        "RESET_CARD_BUSY" => "codex.resetAutomation.busy",
        "RESET_CARD_UNSUPPORTED_ACCOUNT" => "codex.resetHistory.officialUnavailable",
        "RESET_CARD_PENDING_REDEMPTION" | "RESET_CARD_REDEMPTION_ID_CONFLICT" => {
            "codex.resetAutomation.conflict"
        }
        "RESET_CARD_UNCONFIRMED" => "codex.resetAutomation.unknownOutcome",
        _ => return Failure::host(error),
    };
    Failure::new(&error, key)
}

pub(super) async fn execute(command: CodexResetOperation) -> Result<Value, Failure> {
    command.validate().map_err(|_| {
        Failure::new(
            "invalid_reset_arguments",
            "common.automation.operationFailed",
        )
    })?;
    use CodexResetOperation::*;
    match command {
        Cards { account_id } => {
            check_id(&account_id)?;
            let snapshot = Box::pin(codex_quota::fetch_account_reset_credits(&account_id))
                .await
                .map_err(reset_failure)?;
            let credits: Vec<_> = snapshot
                .credits
                .into_iter()
                .map(|credit| {
                    json!({
                        "id": credit.id,
                        "status": credit.status,
                        "resetType": credit.reset_type,
                        "grantedAt": credit.granted_at,
                        "expiresAt": credit.expires_at,
                        "redeemedAt": credit.redeemed_at,
                    })
                })
                .collect();
            Ok(
                json!({"availableCount":snapshot.available_count, "nextExpiresAt":snapshot.next_expires_at,"credits":credits}),
            )
        }
        OfficialHistory { account_id, cursor } => {
            check_id(&account_id)?;
            let page = Box::pin(codex::get_codex_reset_credit_history(account_id, cursor))
                .await
                .map_err(reset_failure)?;
            let events: Vec<_> = page
                .events
                .into_iter()
                .map(|event| {
                    json!({
                        "id": event.id,
                        "kind": event.kind,
                        "occurredAt": event.occurred_at,
                    })
                })
                .collect();
            Ok(json!({"events":events,"nextCursor":page.next_cursor}))
        }
        UsageHistory { account_id, cursor } => {
            check_id(&account_id)?;
            let page = codex::get_codex_reset_usage_history(account_id, cursor)
                .await
                .map_err(reset_failure)?;
            let records: Vec<_> = page
                .records
                .into_iter()
                .map(|record| {
                    json!({
                        "sequence":record.sequence,
                        "redemptionId":record.request_id,
                        "at":record.at,
                        "updatedAt":record.updated_at,
                        "reason":record.reason,
                        "status":record.outcome,
                        "receipt":record.receipt,
                    })
                })
                .collect();
            let legacy_records: Vec<_> = page
                .legacy_records
                .into_iter()
                .map(|record| {
                    json!({
                        "id":record.id,
                        "at":record.at,
                        "reason":record.reason,
                        "status":record.status,
                    })
                })
                .collect();
            Ok(
                json!({"records":records,"legacyRecords":legacy_records,"nextCursor":page.next_cursor}),
            )
        }
        Redeem {
            account_id,
            redemption_id,
            ..
        } => {
            check_id(&account_id)?;
            let outcome = Box::pin(codex_reset_automation::consume_requested(
                &account_id,
                redemption_id,
            ))
            .await
            .map_err(reset_failure)?;
            Ok(json!(outcome))
        }
    }
}
