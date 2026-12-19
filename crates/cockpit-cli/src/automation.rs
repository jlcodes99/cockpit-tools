use anyhow::{anyhow, Context};
use clap::Subcommand;
use cockpit_core::modules::{
    automation_protocol::{
        AccountPlatform, Operation, Outcome, Reply, Request, CODEBUDDY_CN_CLI_TARGET, REQUEST_TYPE,
        RESPONSE_TYPE, VERSION,
    },
    config, i18n,
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::time::timeout;
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[derive(Subcommand)]
pub enum AccountCommand {
    Platforms,
    /// List saved accounts, including cached credits for codebuddy_cn and codebuddy_cn_cli
    List {
        platform: String,
    },
    /// Show quota for one account, optionally refreshing it first
    Quota {
        platform: String,
        account_id: String,
        #[arg(long)]
        refresh: bool,
    },
    /// Switch a desktop client account or use codebuddy_cn_cli to launch a CLI session
    Switch {
        platform: String,
        account_id: String,
        /// Also start the selected client's desktop app or CLI session
        #[arg(long)]
        launch: bool,
    },
    /// Show the bound account and runtime state of the default Codex instance
    CodexStatus,
    /// Add or remove tags on saved Codex accounts
    Tags {
        #[arg(required = true, value_name = "ACCOUNT_ID")]
        account_ids: Vec<String>,
        /// Tag to add; repeat the option to add multiple tags
        #[arg(long = "add", value_name = "TAG")]
        add: Vec<String>,
        /// Tag to remove; repeat the option to remove multiple tags
        #[arg(long = "remove", value_name = "TAG")]
        remove: Vec<String>,
    },
    /// List Codex account groups
    Groups,
    /// Change Codex account group membership
    Group {
        #[command(subcommand)]
        command: AccountGroupCommand,
    },
    /// Merge saved WorkBuddy accounts' local sessions into a target account by UID
    MergeWorkbuddySessions {
        /// Source account UIDs to merge from (identity only; no credentials needed)
        #[arg(required = true)]
        source_uids: Vec<String>,
        /// Target account UID to merge into
        #[arg(long)]
        target: String,
    },
}

#[derive(Subcommand)]
pub enum AccountGroupCommand {
    /// Add accounts to a Codex group (preserves memberships in other groups)
    Add {
        /// Group ID or unique group name
        group: String,
        #[arg(required = true, value_name = "ACCOUNT_ID")]
        account_ids: Vec<String>,
    },
    /// Remove accounts from a Codex group
    Remove {
        /// Group ID or unique group name
        group: String,
        #[arg(required = true, value_name = "ACCOUNT_ID")]
        account_ids: Vec<String>,
    },
    /// Move accounts currently in one Codex group to another
    Move {
        /// Source group ID or unique name
        #[arg(long)]
        from: String,
        /// Destination group ID or unique name
        #[arg(long)]
        to: String,
        #[arg(required = true, value_name = "ACCOUNT_ID")]
        account_ids: Vec<String>,
    },
}

#[derive(Subcommand)]
pub enum ApiServiceCommand {
    Members,
    Add {
        #[arg(required = true)]
        account_ids: Vec<String>,
    },
    Remove {
        #[arg(required = true)]
        account_ids: Vec<String>,
    },
}

#[derive(Subcommand)]
pub enum T3CodeCommand {
    /// List local T3 Code instances and whether they are running
    Instances,
    /// List providers, bindings and eligible accounts with their saved quota windows
    Providers {
        #[arg(long)]
        instance: Option<String>,
        #[arg(long)]
        driver: Option<String>,
    },
    /// Change a provider account. With no --provider, select the provider's default account
    Switch {
        driver: String,
        account_id: String,
        #[arg(long)]
        instance: Option<String>,
        #[arg(long)]
        provider: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum PelicanCommand {
    /// Start a Codex account test and return the new batch immediately
    Start {
        /// Saved Codex account IDs to test
        #[arg(required = true, value_name = "ACCOUNT_ID")]
        account_ids: Vec<String>,
        /// Prompt sent to every tested account
        #[arg(long)]
        prompt: String,
        /// Model ID for the test, for example gpt-6.3-astra
        #[arg(long)]
        model: String,
        /// Reasoning effort accepted by the model
        #[arg(long)]
        effort: String,
        /// Number of accounts tested at the same time
        #[arg(long, default_value_t = 3)]
        concurrency: usize,
    },
    /// Show the active test, including a finished batch until it is dismissed
    Active,
    /// Show a test batch by ID
    Get {
        /// Batch ID returned by start
        batch_id: String,
    },
    /// List saved test batches
    History {
        /// Number of newer batches to skip
        #[arg(long, default_value_t = 0)]
        offset: usize,
        /// Maximum number of batches to return (1-50)
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Stop a running test, or return a saved batch by ID
    Cancel {
        /// Batch ID to stop
        batch_id: String,
    },
}

impl From<T3CodeCommand> for Operation {
    fn from(command: T3CodeCommand) -> Self {
        match command {
            T3CodeCommand::Instances => Self::T3CodeInstances,
            T3CodeCommand::Providers { instance, driver } => Self::T3CodeProviders {
                t3_instance_id: instance,
                driver,
            },
            T3CodeCommand::Switch {
                driver,
                account_id,
                instance,
                provider,
            } => Self::T3CodeSwitchProvider {
                t3_instance_id: instance,
                driver,
                provider_instance_id: provider,
                account_id,
            },
        }
    }
}

impl From<PelicanCommand> for Operation {
    fn from(command: PelicanCommand) -> Self {
        match command {
            PelicanCommand::Start {
                account_ids,
                prompt,
                model,
                effort,
                concurrency,
            } => Self::CodexPelicanStart {
                account_ids,
                prompt,
                model,
                effort,
                concurrency,
            },
            PelicanCommand::Active => Self::CodexPelicanActive,
            PelicanCommand::Get { batch_id } => Self::CodexPelicanGet { batch_id },
            PelicanCommand::History { offset, limit } => {
                Self::CodexPelicanHistory { offset, limit }
            }
            PelicanCommand::Cancel { batch_id } => Self::CodexPelicanCancel { batch_id },
        }
    }
}

impl From<AccountGroupCommand> for Operation {
    fn from(command: AccountGroupCommand) -> Self {
        match command {
            AccountGroupCommand::Add { group, account_ids } => {
                Self::CodexAccountGroupAdd { group, account_ids }
            }
            AccountGroupCommand::Remove { group, account_ids } => {
                Self::CodexAccountGroupRemove { group, account_ids }
            }
            AccountGroupCommand::Move {
                from,
                to,
                account_ids,
            } => Self::CodexAccountGroupMove {
                from_group: from,
                to_group: to,
                account_ids,
            },
        }
    }
}

#[derive(Deserialize)]
struct ServerStatus {
    ws_port: u16,
    #[serde(default)]
    auth_token: String,
    #[serde(default)]
    automation_version: u32,
    #[serde(default)]
    automation_switch_targets: Vec<String>,
    #[serde(default)]
    automation_query_targets: Vec<String>,
    #[serde(default)]
    automation_features: Vec<String>,
}

fn message(key: &str) -> String {
    let locale = config::get_user_config().language;
    i18n::translate(&locale, key, &[])
}

#[derive(Debug)]
pub(crate) struct RequestError {
    pub(crate) code: &'static str,
    detail: anyhow::Error,
}

impl RequestError {
    fn new(code: &'static str, detail: anyhow::Error) -> Self {
        Self { code, detail }
    }
}

impl std::fmt::Display for RequestError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.detail.fmt(formatter)
    }
}

impl std::error::Error for RequestError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.detail.as_ref())
    }
}

fn parse_platform(value: &str) -> Result<AccountPlatform, RequestError> {
    AccountPlatform::ALL
        .iter()
        .copied()
        .find(|platform| platform.as_str() == value)
        .ok_or_else(|| {
            RequestError::new(
                "invalid_platform",
                anyhow!(
                    "{} ({})",
                    message("common.automation.invalidPlatform"),
                    value
                ),
            )
        })
}

pub async fn run_account(command: AccountCommand, json: bool) -> anyhow::Result<()> {
    print_outcome(
        call_account(command).await.map_err(|error| error.detail)?,
        json,
    )
}

pub(crate) async fn call_account(command: AccountCommand) -> Result<Outcome, RequestError> {
    let command = match command {
        AccountCommand::Platforms => {
            let platforms: Vec<_> = AccountPlatform::ALL
                .iter()
                .map(|platform| platform.as_str())
                .chain(std::iter::once(CODEBUDDY_CN_CLI_TARGET))
                .collect();
            return Ok(Outcome::Ok {
                data: serde_json::json!(platforms),
            });
        }
        AccountCommand::List { platform } if platform == CODEBUDDY_CN_CLI_TARGET => {
            Operation::ListCodebuddyCnCli
        }
        AccountCommand::List { platform } => Operation::List {
            platform: parse_platform(&platform)?,
        },
        AccountCommand::Quota {
            platform,
            account_id,
            refresh,
        } if platform == CODEBUDDY_CN_CLI_TARGET => Operation::CodebuddyCnCliQuota {
            account_id,
            refresh,
        },
        AccountCommand::Quota {
            platform,
            account_id,
            refresh,
        } => Operation::Quota {
            platform: parse_platform(&platform)?,
            account_id,
            refresh,
        },
        AccountCommand::Switch {
            platform,
            account_id,
            ..
        } if platform == CODEBUDDY_CN_CLI_TARGET => Operation::LaunchCodebuddyCnCli { account_id },
        AccountCommand::Switch {
            platform,
            account_id,
            launch: true,
        } => Operation::SwitchAndStart {
            platform: parse_platform(&platform)?,
            account_id,
        },
        AccountCommand::Switch {
            platform,
            account_id,
            launch: false,
        } => Operation::Switch {
            platform: parse_platform(&platform)?,
            account_id,
        },
        AccountCommand::CodexStatus => Operation::CodexDefaultStatus,
        AccountCommand::Tags {
            account_ids,
            add,
            remove,
        } => Operation::CodexAccountTagsUpdate {
            account_ids,
            add,
            remove,
        },
        AccountCommand::Groups => Operation::CodexAccountGroupsList,
        AccountCommand::Group { command } => command.into(),
        AccountCommand::MergeWorkbuddySessions {
            source_uids,
            target,
        } => Operation::MergeWorkbuddySessions {
            source_uids,
            target_uid: target,
        },
    };
    call(command).await
}

pub async fn run_api_service(command: ApiServiceCommand, json: bool) -> anyhow::Result<()> {
    print_outcome(
        call_api_service(command)
            .await
            .map_err(|error| error.detail)?,
        json,
    )
}

pub(crate) async fn call_api_service(command: ApiServiceCommand) -> Result<Outcome, RequestError> {
    let command = match command {
        ApiServiceCommand::Members => Operation::ApiMembers,
        ApiServiceCommand::Add { account_ids } => Operation::ApiAdd { account_ids },
        ApiServiceCommand::Remove { account_ids } => Operation::ApiRemove { account_ids },
    };
    call(command).await
}

fn print_outcome(outcome: Outcome, json: bool) -> anyhow::Result<()> {
    let data = match outcome {
        Outcome::Ok { data } => data,
        Outcome::Error { code, message } => return Err(anyhow!("{code}: {message}")),
    };
    let output = if json {
        serde_json::to_string(&data)?
    } else {
        serde_json::to_string_pretty(&data)?
    };
    println!("{output}");
    Ok(())
}

pub(super) async fn run_operation(command: Operation, json: bool) -> anyhow::Result<()> {
    print_outcome(call(command).await.map_err(|error| error.detail)?, json)
}

pub(super) async fn call(command: Operation) -> Result<Outcome, RequestError> {
    let host_unavailable = |error: anyhow::Error| RequestError::new("host_unavailable", error);
    let server = tokio::task::spawn_blocking(|| {
        let status_path = config::get_server_status_path().map_err(anyhow::Error::msg)?;
        let status = std::fs::read(status_path)
            .with_context(|| message("common.automation.hostUnavailable"))?;
        serde_json::from_slice(&status)
            .with_context(|| message("common.automation.hostUnavailable"))
    })
    .await
    .map_err(|error| host_unavailable(error.into()))?
    .map_err(host_unavailable)?;
    request(server, command).await
}

async fn request(server: ServerStatus, command: Operation) -> Result<Outcome, RequestError> {
    if server.automation_version != VERSION {
        return Err(RequestError::new(
            "version_mismatch",
            anyhow!(
                "version_mismatch: {}",
                message("common.automation.versionMismatch")
            ),
        ));
    }
    if server.auth_token.is_empty() {
        return Err(RequestError::new(
            "unauthorized",
            anyhow!(
                "unauthorized: {}",
                message("common.automation.unauthorized")
            ),
        ));
    }
    if command.required_feature().is_some_and(|feature| {
        !server
            .automation_features
            .iter()
            .any(|supported| supported == feature)
    }) {
        return Err(RequestError::new(
            "unsupported_host_feature",
            anyhow!(
                "unsupported_host_feature: {}",
                message("common.automation.hostFeatureUnavailable")
            ),
        ));
    }
    let requirement = match &command {
        Operation::ListCodebuddyCnCli | Operation::CodebuddyCnCliQuota { .. } => {
            Some((&server.automation_query_targets, "unsupported_query_target"))
        }
        Operation::LaunchCodebuddyCnCli { .. } => Some((
            &server.automation_switch_targets,
            "unsupported_switch_target",
        )),
        _ => None,
    };
    if let Some((targets, error_code)) = requirement {
        if !targets
            .iter()
            .any(|target| target == CODEBUDDY_CN_CLI_TARGET)
        {
            return Err(RequestError::new(error_code, anyhow!(
                "{error_code} ({CODEBUDDY_CN_CLI_TARGET}): Update the Cockpit Tools desktop app and try again."
            )));
        }
    }
    let url = format!("ws://127.0.0.1:{}", server.ws_port);
    let (mut socket, _) = timeout(Duration::from_secs(5), connect_async(url))
        .await
        .context("AUTOMATION_CONNECT_TIMEOUT")
        .map_err(|error| RequestError::new("connect_timeout", error))?
        .with_context(|| message("common.automation.hostUnavailable"))
        .map_err(|error| RequestError::new("host_unavailable", error))?;
    let request_id = uuid::Uuid::new_v4().to_string();
    let request = Request {
        version: VERSION,
        request_id: request_id.clone(),
        auth_token: server.auth_token,
        command,
    };
    let request = json!({ "type": REQUEST_TYPE, "payload": request }).to_string();

    timeout(Duration::from_secs(120), async {
        socket
            .send(Message::Text(request.into()))
            .await
            .map_err(|error| RequestError::new("disconnected", error.into()))?;
        while let Some(message) = socket.next().await {
            let Message::Text(text) =
                message.map_err(|error| RequestError::new("disconnected", error.into()))?
            else {
                continue;
            };
            let event: Value = serde_json::from_str(&text)
                .map_err(|error| RequestError::new("invalid_response", error.into()))?;
            if event["type"] != RESPONSE_TYPE || event["payload"]["requestId"] != request_id {
                continue;
            }
            let reply: Reply = serde_json::from_value(event["payload"].clone())
                .map_err(|error| RequestError::new("invalid_response", error.into()))?;
            if reply.version != VERSION {
                return Err(RequestError::new(
                    "version_mismatch",
                    anyhow!("AUTOMATION_VERSION_MISMATCH"),
                ));
            }
            return Ok(reply.outcome);
        }
        Err(RequestError::new(
            "disconnected",
            anyhow!("AUTOMATION_DISCONNECTED"),
        ))
    })
    .await
    .with_context(|| message("common.automation.responseTimeout"))
    .map_err(|error| RequestError::new("response_timeout", error))?
}
