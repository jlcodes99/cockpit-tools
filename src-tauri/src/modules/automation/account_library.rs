use super::{accounts, blocking, check_id, Failure, Platform};
use crate::commands;
use crate::modules::automation_protocol::AccountLibraryOperation;
use serde_json::{json, Value};

pub(super) async fn execute(command: AccountLibraryOperation) -> Result<Value, Failure> {
    command.validate().map_err(|_| {
        Failure::new(
            "invalid_account_arguments",
            "common.automation.operationFailed",
        )
    })?;
    use AccountLibraryOperation::*;
    use Platform::*;
    match command {
        SetTags {
            platform,
            account_id,
            tags,
        } => {
            check_id(&account_id)?;
            accounts::lookup(platform, account_id.clone(), |_| ()).await?;
            set_tags(platform, account_id, tags).await
        }
        SetNote {
            platform,
            account_id,
            note,
        } => {
            check_id(&account_id)?;
            accounts::lookup(platform, account_id.clone(), |_| ()).await?;
            match platform {
                Antigravity | AntigravityIde => {
                    commands::account::update_account_notes(account_id.clone(), note)
                        .await
                        .map(|_| ())
                }
                Codex => commands::codex::update_codex_account_note(
                    account_id.clone(),
                    Some(note),
                    None,
                    None,
                    None,
                    None,
                    None,
                )
                .await
                .map(|_| ()),
                Claude => {
                    commands::claude::update_claude_account_note(account_id.clone(), Some(note))
                        .map(|_| ())
                }
                _ => unreachable!("platform checked by account management request validation"),
            }
            .map_err(Failure::host)?;
            Ok(json!({"accountId": account_id, "updated": true}))
        }
        SetName { account_id, name } => {
            check_id(&account_id)?;
            accounts::lookup(Codex, account_id.clone(), |_| ()).await?;
            let summary = blocking(move || {
                use accounts::AccountProjection;
                commands::codex::update_codex_account_name(account_id, name)
                    .map(|account| account.summary())
            })
            .await?;
            Ok(json!(summary))
        }
        RecycleList { platform } => match platform {
            Codex => commands::codex::list_codex_recycled_accounts()
                .await
                .map(|rows| json!(rows)),
            Antigravity | AntigravityIde => commands::account::list_antigravity_recycled_accounts()
                .await
                .map(|rows| json!(rows)),
            _ => unreachable!("platform checked by account management request validation"),
        }
        .map_err(Failure::host),
        RecycleMove {
            platform,
            account_id,
        } => {
            check_id(&account_id)?;
            accounts::lookup(platform, account_id.clone(), |_| ()).await?;
            match platform {
                Codex => commands::codex::delete_codex_account(account_id.clone()).await,
                Antigravity | AntigravityIde => {
                    commands::account::delete_account(account_id.clone()).await
                }
                _ => unreachable!("platform checked by account management request validation"),
            }
            .map_err(Failure::host)?;
            Ok(json!({"accountId":account_id, "recycled":true}))
        }
        RecycleRestore {
            platform,
            recycle_id,
        } => {
            match platform {
                Codex => commands::codex::restore_codex_recycled_account(recycle_id.clone()).await,
                Antigravity | AntigravityIde => {
                    commands::account::restore_antigravity_recycled_account(recycle_id.clone())
                        .await
                }
                _ => unreachable!("platform checked by account management request validation"),
            }
            .map_err(Failure::host)?;
            Ok(json!({"recycleId":recycle_id, "restored":true}))
        }
        RecyclePurge {
            platform,
            recycle_id,
            ..
        } => {
            match platform {
                Codex => commands::codex::delete_codex_recycled_account(recycle_id.clone()).await,
                Antigravity | AntigravityIde => {
                    commands::account::delete_antigravity_recycled_accounts(
                        vec![recycle_id.clone()],
                    )
                    .await
                }
                _ => unreachable!("platform checked by account management request validation"),
            }
            .map_err(Failure::host)?;
            Ok(json!({"recycleId":recycle_id, "permanentlyRemoved":true}))
        }
    }
}

async fn set_tags(
    platform: Platform,
    account_id: String,
    tags: Vec<String>,
) -> Result<Value, Failure> {
    use accounts::{AccountProjection, AccountSummary};
    use Platform::*;

    fn summary<T: AccountProjection>(updated: Result<T, String>) -> Result<AccountSummary, String> {
        updated.map(|account| account.summary())
    }

    let updated = match platform {
        Antigravity | AntigravityIde => {
            summary(commands::account::update_account_tags(account_id, tags).await)
        }
        Codex => summary(commands::codex::update_codex_account_tags(account_id, tags).await),
        Copilot => summary(
            commands::github_copilot::update_github_copilot_account_tags(account_id, tags).await,
        ),
        Windsurf => {
            summary(commands::windsurf::update_windsurf_account_tags(account_id, tags).await)
        }
        Kiro => summary(commands::kiro::update_kiro_account_tags(account_id, tags).await),
        Cursor => summary(commands::cursor::update_cursor_account_tags(account_id, tags).await),
        Codebuddy => {
            summary(commands::codebuddy::update_codebuddy_account_tags(account_id, tags).await)
        }
        CodebuddyCn => summary(
            commands::codebuddy_cn::update_codebuddy_cn_account_tags(account_id, tags).await,
        ),
        Trae | TraeSolo | TraeCn | TraeSoloCn => {
            summary(commands::trae::update_trae_account_tags(account_id, tags).await)
        }
        Workbuddy => {
            summary(commands::workbuddy::update_workbuddy_account_tags(account_id, tags).await)
        }
        WorkbuddyAi => summary(
            commands::workbuddy_ai::update_workbuddy_ai_account_tags(account_id, tags).await,
        ),
        Minimax => summary(
            commands::minimax_code::update_minimax_code_account_tags(account_id, tags).await,
        ),
        Claude | Zed | Grok | Qoder | QoderCn | Zcode => {
            let result = blocking(move || match platform {
                Claude => summary(commands::claude::update_claude_account_tags(
                    account_id, tags,
                )),
                Zed => summary(commands::zed::update_zed_account_tags(account_id, tags)),
                Grok => summary(commands::grok::update_grok_account_tags(account_id, tags)),
                Qoder => summary(commands::qoder::update_qoder_account_tags(account_id, tags)),
                QoderCn => summary(commands::qoder_cn::update_qoder_cn_account_tags(
                    account_id, tags,
                )),
                Zcode => summary(commands::zcode::update_zcode_account_tags(account_id, tags)),
                _ => unreachable!("synchronous tag handlers selected in outer dispatch"),
            })
            .await?;
            return Ok(json!(result));
        }
    }
    .map_err(Failure::host)?;
    Ok(json!(updated))
}
