use cockpit_core::modules::automation_protocol::{Operation, Outcome, PelicanProviderTarget};
use rmcp::handler::server::common::schema_for_output;
use rmcp::handler::server::{router::tool::ToolRouter, wrapper::Parameters};
use rmcp::model::{CallToolResult, Implementation, ServerCapabilities, ServerConfig};
use rmcp::schemars::{self, JsonSchema};
use rmcp::{tool, tool_handler, tool_router, ServerHandler, ServiceExt};
use serde::Deserialize;
use serde_json::json;

use crate::automation::{self, AccountCommand, ApiServiceCommand, RequestError};

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct PlatformInput {
    /// Exact platform or target ID returned by list_platforms.
    platform: String,
    /// Only return accounts carrying at least one of these tags.
    tags: Option<Vec<String>>,
    /// Only return pinned accounts.
    pinned: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct AccountInput {
    /// Exact platform or target ID returned by list_platforms.
    platform: String,
    /// Saved account ID returned by list_accounts for this target.
    account_id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct SwitchAccountInput {
    /// Exact client target ID from check_connection or list_platforms.
    platform: String,
    /// Saved account ID from list_accounts for that target.
    account_id: String,
    /// Explicitly start or restart the target. When omitted, use the existing platform switch behavior.
    #[serde(default)]
    launch_after_switch: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct T3InstanceInput {
    /// ID from list_t3code_instances. Defaults to the default T3 Code instance.
    t3_instance_id: Option<String>,
    /// Limit the response to one driver when known, for example antigravity.
    driver: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct T3SwitchInput {
    /// ID from list_t3code_instances. Defaults to the default T3 Code instance.
    t3_instance_id: Option<String>,
    /// Exact driver ID from list_t3code_providers.
    driver: String,
    /// Existing provider instance ID. Omit to change the driver's default account.
    provider_instance_id: Option<String>,
    /// Eligible Cockpit account ID returned by list_t3code_providers for the driver.
    account_id: String,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
struct ConnectionResult {
    connected: bool,
    protocol_version: u32,
    targets: Vec<ClientTarget>,
}

#[derive(JsonSchema)]
#[allow(dead_code)]
struct ClientTarget {
    id: String,
    launch: LaunchBehavior,
}

#[derive(JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
enum LaunchBehavior {
    /// The client normally starts or restarts as part of switching.
    Native,
    /// Switching follows platform settings. Pass launchAfterSwitch to request a launch.
    Optional,
    /// The target can dispatch a terminal session.
    Terminal,
    /// Desktop or terminal behavior depends on the saved account's sign-in type.
    DependsOnAccount,
}

#[derive(JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
enum SwitchEffect {
    ClientCredentialsApplied,
    ClientStarted,
    CliLaunchDispatched,
    AccountProfilePrepared,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
struct SwitchResult {
    platform: String,
    account_id: String,
    effect: SwitchEffect,
    /// Warning codes, including client_launch_failed if the account changed but launching failed.
    warnings: Vec<String>,
}

#[derive(JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
enum T3SwitchEffect {
    ProviderAccountAppliedLive,
    ProviderBindingSaved,
    DefaultSelectionQueued,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
struct CodexDefaultStatus {
    instance_id: String,
    /// Configured account binding, which may differ from the process's live login.
    bound_account_id: Option<String>,
    running: bool,
    launch_mode: String,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
struct T3SwitchResult {
    t3_instance_id: String,
    driver: String,
    provider_instance_id: String,
    account_id: String,
    effect: T3SwitchEffect,
    applied_live: bool,
    restart_required: bool,
    running: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct AccountIds {
    /// IDs from list_accounts for the codex platform.
    account_ids: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct MemberIds {
    /// accountId values from list_api_service_members.
    member_ids: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct PelicanStartInput {
    /// Test mode: benchmark (default) or fingerprint.
    mode: Option<String>,
    /// Saved Codex account IDs to test. Required for benchmark mode.
    account_ids: Option<Vec<String>>,
    /// Saved model-provider targets for fingerprint tests.
    provider_targets: Option<Vec<PelicanProviderTargetInput>>,
    /// Prompt sent to every tested account. Required in benchmark mode.
    prompt: Option<String>,
    /// Model ID for the test, for example gpt-6.3-astra. Required for accounts.
    model: Option<String>,
    /// Reasoning effort accepted by the model. Required in benchmark mode.
    effort: Option<String>,
    /// Number of targets tested at the same time (1-10). Defaults to 3.
    concurrency: Option<usize>,
    /// Use rendered prompt images in fingerprint mode.
    fingerprint_image: Option<bool>,
    /// Enable the differential tokenizer probe in fingerprint mode.
    fingerprint_tokenizer: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct PelicanProviderTargetInput {
    /// Provider ID from list_pelican_provider_targets.
    provider_id: String,
    /// API key ID from list_pelican_provider_targets.
    api_key_id: String,
    /// Model ID for this provider target.
    model: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct PelicanBatchInput {
    /// Batch ID returned by start_pelican_test.
    batch_id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct PelicanHistoryInput {
    /// Number of newer batches to skip. Defaults to 0.
    offset: Option<usize>,
    /// Maximum number of batches to return (1-50). Defaults to 20.
    limit: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct CodexAliasInput {
    account_id: String,
    /// Local display label, up to 48 characters. Use an empty string to clear.
    alias: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct CodexTagUpdateInput {
    /// Saved Codex account IDs.
    account_ids: Vec<String>,
    /// Tags to add; omitted when only removing tags.
    add: Option<Vec<String>>,
    /// Tags to remove; omitted when only adding tags.
    remove: Option<Vec<String>>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct CodexPinInput {
    /// Saved Codex account IDs.
    account_ids: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct CodexGroupMembershipInput {
    /// Group ID or unique group name.
    group: String,
    /// Saved Codex account IDs.
    account_ids: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct CodexGroupMoveInput {
    /// Source group ID or unique group name.
    from_group: String,
    /// Destination group ID or unique group name.
    to_group: String,
    /// Saved Codex account IDs.
    account_ids: Vec<String>,
}

struct CockpitMcp {
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl CockpitMcp {
    fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "Verify the authenticated connection to the Cockpit desktop app in the configured local profile. Returns the supported client targets and how they launch, without listing accounts.",
        output_schema = schema_for_output::<ConnectionResult>(),
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn check_connection(&self) -> CallToolResult {
        tool_result(automation::call(Operation::Health).await, None)
    }

    #[tool(
        description = "List the local Cockpit CLI's supported platform and target IDs.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_platforms(&self) -> CallToolResult {
        tool_result(
            automation::call_account(AccountCommand::Platforms).await,
            Some("platforms"),
        )
    }

    #[tool(
        description = "List a platform's saved Cockpit accounts with IDs, display information, original plans, tags, and pinned state. Optional tags filter by any matching tag; pinned limits results to pinned accounts.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_accounts(&self, Parameters(input): Parameters<PlatformInput>) -> CallToolResult {
        tool_result(
            automation::call_account(AccountCommand::List {
                platform: input.platform,
                tags: input.tags.unwrap_or_default(),
                pinned: input.pinned.unwrap_or(false),
            })
            .await,
            Some("accounts"),
        )
    }

    #[tool(
        description = "Read one account's last saved quota. quota.status describes availability and quota.data is platform-specific.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn get_account_quota(
        &self,
        Parameters(input): Parameters<AccountInput>,
    ) -> CallToolResult {
        account_quota(input, false).await
    }

    #[tool(
        description = "Request a live quota refresh for one account, then return its quota and refresh status. May contact the platform.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn refresh_account_quota(
        &self,
        Parameters(input): Parameters<AccountInput>,
    ) -> CallToolResult {
        account_quota(input, true).await
    }

    #[tool(
        description = "Apply a saved account to the target's default client. Set launchAfterSwitch to explicitly start or restart the client. Omitting it keeps the platform's normal switch behavior, which may already start the client. Use switch_t3code_provider_account for an account inside T3 Code.",
        output_schema = schema_for_output::<SwitchResult>(),
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false
        )
    )]
    async fn switch_account(
        &self,
        Parameters(input): Parameters<SwitchAccountInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call_account(AccountCommand::Switch {
                platform: input.platform,
                account_id: input.account_id,
                launch: input.launch_after_switch,
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "Read the default Codex instance's configured account binding, process running state and launch mode.",
        output_schema = schema_for_output::<CodexDefaultStatus>(),
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn get_codex_default_status(&self) -> CallToolResult {
        tool_result(automation::call(Operation::CodexDefaultStatus).await, None)
    }

    #[tool(
        description = "List T3 Code desktop instances, their IDs and running status. Use the returned ID to target a named instance.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_t3code_instances(&self) -> CallToolResult {
        tool_result(
            automation::call(Operation::T3CodeInstances).await,
            Some("instances"),
        )
    }

    #[tool(
        description = "List providers, current bindings and eligible Cockpit accounts with cached quota windows inside the chosen T3 Code instance. The default T3 Code instance is used when no ID is provided.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_t3code_providers(
        &self,
        Parameters(input): Parameters<T3InstanceInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call(Operation::T3CodeProviders {
                t3_instance_id: input.t3_instance_id,
                driver: input.driver,
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "Change a provider account inside T3 Code. Omit providerInstanceId to set the driver's default account. An account already bound to a parallel provider can be queued for promotion. Return whether the binding applied live, was saved, or was queued.",
        output_schema = schema_for_output::<T3SwitchResult>(),
        annotations(read_only_hint = false, destructive_hint = true, idempotent_hint = false)
    )]
    async fn switch_t3code_provider_account(
        &self,
        Parameters(input): Parameters<T3SwitchInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call(Operation::T3CodeSwitchProvider {
                t3_instance_id: input.t3_instance_id,
                driver: input.driver,
                provider_instance_id: input.provider_instance_id,
                account_id: input.account_id,
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "List configured Codex API Service members, including member and source account IDs, access mode, and pause state.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_api_service_members(&self) -> CallToolResult {
        tool_result(
            automation::call_api_service(ApiServiceCommand::Members).await,
            Some("members"),
        )
    }

    #[tool(
        description = "Add saved Codex accounts to the local Codex API Service with its existing access rules. Returns added IDs and skip reasons.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    async fn add_api_service_members(
        &self,
        Parameters(input): Parameters<AccountIds>,
    ) -> CallToolResult {
        tool_result(
            automation::call_api_service(ApiServiceCommand::Add {
                account_ids: input.account_ids,
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "Remove specified members from the Codex API Service. Use member accountId values. Saved source accounts are retained.",
        annotations(read_only_hint = false, destructive_hint = true)
    )]
    async fn remove_api_service_members(
        &self,
        Parameters(input): Parameters<MemberIds>,
    ) -> CallToolResult {
        tool_result(
            automation::call_api_service(ApiServiceCommand::Remove {
                account_ids: input.member_ids,
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "Start a Codex Pelican test. The default benchmark mode runs one prompt across saved Codex accounts. Fingerprint mode (mode=fingerprint) identifies the underlying model and supports official accounts, saved model-provider targets and image/tokenizer options. The desktop app runs the test in the background and consumes quota; the new batch is returned immediately. Inspect it with get_pelican_test or list_pelican_tests.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = true,
            idempotent_hint = false
        )
    )]
    async fn start_pelican_test(
        &self,
        Parameters(input): Parameters<PelicanStartInput>,
    ) -> CallToolResult {
        let mode = match automation::parse_pelican_mode(input.mode.as_deref()) {
            Ok(mode) => mode,
            Err(message) => {
                return CallToolResult::structured_error(json!({
                    "code": "invalid_request",
                    "message": message,
                }))
            }
        };
        let provider_targets = input
            .provider_targets
            .unwrap_or_default()
            .into_iter()
            .map(|target| PelicanProviderTarget {
                provider_id: target.provider_id,
                api_key_id: target.api_key_id,
                model: target.model,
            })
            .collect();
        let operation = match automation::pelican_start_operation(
            mode,
            input.account_ids.unwrap_or_default(),
            provider_targets,
            input.prompt,
            input.model,
            input.effort,
            input.concurrency.unwrap_or(3),
            input.fingerprint_image.unwrap_or(false),
            input.fingerprint_tokenizer.unwrap_or(false),
        ) {
            Ok(operation) => operation,
            Err(message) => {
                return CallToolResult::structured_error(json!({
                    "code": "invalid_request",
                    "message": message,
                }))
            }
        };
        tool_result(automation::call(operation).await, None)
    }

    #[tool(
        description = "List saved Codex model-provider API key targets available to Pelican fingerprint tests. Returns provider and API key IDs with their saved model catalogs; API key secrets are not returned.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_pelican_provider_targets(&self) -> CallToolResult {
        tool_result(
            automation::call(Operation::CodexPelicanProviderTargets).await,
            Some("targets"),
        )
    }

    #[tool(
        description = "Show the active Codex account test, including a completed batch until it is dismissed. Returns null when there is no active batch.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn get_active_pelican_test(&self) -> CallToolResult {
        tool_result(automation::call(Operation::CodexPelicanActive).await, None)
    }

    #[tool(
        description = "Show one Codex account test batch by ID, including per-account timing, status and token usage.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn get_pelican_test(
        &self,
        Parameters(input): Parameters<PelicanBatchInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call(Operation::CodexPelicanGet {
                batch_id: input.batch_id,
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "List saved Codex account test batches, newest first. Use offset and limit to page through the history.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_pelican_tests(
        &self,
        Parameters(input): Parameters<PelicanHistoryInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call(Operation::CodexPelicanHistory {
                offset: input.offset.unwrap_or(0),
                limit: input.limit.unwrap_or(20),
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "Stop a running Codex account test. Saved results are kept; a completed batch is returned unchanged.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true
        )
    )]
    async fn cancel_pelican_test(
        &self,
        Parameters(input): Parameters<PelicanBatchInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call(Operation::CodexPelicanCancel {
                batch_id: input.batch_id,
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "Set or clear the local display alias for one saved Codex account. The provider's account name is preserved.",
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false, idempotent_hint = true)
    )]
    async fn update_codex_account_alias(
        &self,
        Parameters(input): Parameters<CodexAliasInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call(Operation::CodexAccountAliasUpdate {
                account_id: input.account_id,
                alias: input.alias,
            }).await,
            None,
        )
    }

    #[tool(
        description = "Add or remove tags on saved Codex accounts. Tags are trimmed, lowercased and deduplicated; other existing tags are preserved. At least one tag to add or remove is required.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            open_world_hint = false,
            idempotent_hint = false
        )
    )]
    async fn update_codex_account_tags(
        &self,
        Parameters(input): Parameters<CodexTagUpdateInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call(Operation::CodexAccountTagsUpdate {
                account_ids: input.account_ids,
                add: input.add.unwrap_or_default(),
                remove: input.remove.unwrap_or_default(),
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "Pin saved Codex accounts so they stay at the top in the image account picker and account overview. Pin state is display-only and does not change routing priority.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = false,
            idempotent_hint = true
        )
    )]
    async fn pin_codex_accounts(
        &self,
        Parameters(input): Parameters<CodexPinInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call(Operation::CodexAccountPinUpdate {
                account_ids: input.account_ids,
                pinned: true,
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "Remove the pin from saved Codex accounts.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = false,
            idempotent_hint = true
        )
    )]
    async fn unpin_codex_accounts(
        &self,
        Parameters(input): Parameters<CodexPinInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call(Operation::CodexAccountPinUpdate {
                account_ids: input.account_ids,
                pinned: false,
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "List Codex account groups, including member account IDs and the current group revision. Empty groups may omit accountIds.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_codex_account_groups(&self) -> CallToolResult {
        tool_result(
            automation::call(Operation::CodexAccountGroupsList).await,
            None,
        )
    }

    #[tool(
        description = "Add saved Codex accounts to a group by group ID or unique name. Existing memberships in other groups are preserved.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = false,
            idempotent_hint = true
        )
    )]
    async fn add_codex_group_members(
        &self,
        Parameters(input): Parameters<CodexGroupMembershipInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call(Operation::CodexAccountGroupAdd {
                group: input.group,
                account_ids: input.account_ids,
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "Remove saved Codex accounts from a group by group ID or unique name. Memberships in other groups are preserved.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            open_world_hint = false,
            idempotent_hint = true
        )
    )]
    async fn remove_codex_group_members(
        &self,
        Parameters(input): Parameters<CodexGroupMembershipInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call(Operation::CodexAccountGroupRemove {
                group: input.group,
                account_ids: input.account_ids,
            })
            .await,
            None,
        )
    }

    #[tool(
        description = "Move saved Codex accounts from one group to another by group ID or unique name. Only selected accounts currently in the source group are transferred; their source membership is removed, their destination membership is added, and memberships in unrelated groups are preserved.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            open_world_hint = false,
            idempotent_hint = true
        )
    )]
    async fn move_codex_group_members(
        &self,
        Parameters(input): Parameters<CodexGroupMoveInput>,
    ) -> CallToolResult {
        tool_result(
            automation::call(Operation::CodexAccountGroupMove {
                from_group: input.from_group,
                to_group: input.to_group,
                account_ids: input.account_ids,
            })
            .await,
            None,
        )
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for CockpitMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_server_info(
            Implementation::new("cockpit-tools", env!("COCKPIT_CLI_VERSION")),
        )
    }
}

async fn account_quota(input: AccountInput, refresh: bool) -> CallToolResult {
    tool_result(
        automation::call_account(AccountCommand::Quota {
            platform: input.platform,
            account_id: input.account_id,
            refresh,
        })
        .await,
        None,
    )
}

fn tool_result(result: Result<Outcome, RequestError>, field: Option<&str>) -> CallToolResult {
    match result {
        Ok(Outcome::Ok { data }) => {
            let data = match field {
                Some(field) => json!({ field: data }),
                None => data,
            };
            if data.is_object() {
                CallToolResult::structured(data)
            } else {
                CallToolResult::success(vec![rmcp::model::ContentBlock::text(data.to_string())])
            }
        }
        Ok(Outcome::Error { code, message }) => {
            CallToolResult::structured_error(json!({ "code": code, "message": message }))
        }
        Err(error) => CallToolResult::structured_error(
            json!({ "code": error.code, "message": error.to_string() }),
        ),
    }
}

pub(crate) async fn serve() -> anyhow::Result<()> {
    CockpitMcp::new()
        .serve(rmcp::transport::stdio_pipes())
        .await?
        .waiting()
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_result_omits_structured_content_for_null_and_preserves_objects() {
        let null_result = tool_result(Ok(Outcome::Ok { data: serde_json::Value::Null }), None);
        assert!(null_result.structured_content.is_none());
        assert_ne!(null_result.is_error, Some(true));
        assert!(!null_result.content.is_empty());

        for value in [json!(["one", "two"]), json!(123), json!("a")] {
            let result = tool_result(Ok(Outcome::Ok { data: value }), None);
            assert!(result.structured_content.is_none());
            assert!(!result.content.is_empty());
        }

        let obj_result = tool_result(
            Ok(Outcome::Ok { data: json!({ "status": "idle" }) }),
            None,
        );
        assert_eq!(obj_result.structured_content, Some(json!({ "status": "idle" })));
    }
}
