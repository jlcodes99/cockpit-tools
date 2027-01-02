use anyhow::{anyhow, Context};
use clap::{Subcommand, ValueEnum};
use cockpit_core::modules::{
    automation_protocol::{
        AccountPlatform, CodexAccountImport, CodexAccountProxyUpdate, Operation, Outcome,
        PelicanProviderTarget, Reply, Request, CODEBUDDY_CN_CLI_TARGET, CODEX_ACCOUNT_PIN_FEATURE,
        REQUEST_TYPE, RESPONSE_TYPE, VERSION,
    },
    config, i18n,
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::Duration;
use tokio::time::timeout;
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[derive(Subcommand)]
pub enum AccountCommand {
    Platforms,
    /// List saved accounts, including cached credits for codebuddy_cn and codebuddy_cn_cli
    List {
        platform: String,
        /// Only return accounts carrying at least one of the specified tags (repeat for multiple tags)
        #[arg(long = "tag", value_name = "TAG")]
        tags: Vec<String>,
        /// Only return pinned accounts
        #[arg(long)]
        pinned: bool,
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
    /// Import local Codex account files without contacting providers
    Import {
        /// Local account files (repeat --file or specify several paths)
        #[arg(long = "file", required = true, num_args = 1.., value_name = "PATH")]
        file_paths: Vec<String>,
        /// Skip online checks (always enabled)
        #[arg(long, default_value_t = true)]
        no_check: bool,
        /// Existing group ID or unique group name
        #[arg(long)]
        group: Option<String>,
        /// Tag to add (repeat for multiple tags)
        #[arg(long = "tag", value_name = "TAG")]
        tags: Vec<String>,
        /// Bind a proxy without testing connectivity
        #[arg(long, value_name = "URL")]
        proxy: Option<String>,
        /// Require this ISO-3166 alpha-2 exit country code before launch (e.g. TW, US, JP)
        #[arg(long, value_name = "ISO_CODE")]
        country: Option<String>,
    },
    /// Update saved Codex account egress proxy and pre-launch exit country check without network probes
    #[command(group(
        clap::ArgGroup::new("proxy_update")
            .required(true)
            .multiple(true)
            .args(["url", "clear", "country", "clear_country"])
    ))]
    Proxy {
        #[arg(required = true, value_name = "ACCOUNT_ID")]
        account_ids: Vec<String>,
        /// Bind or replace the account egress proxy URL without testing connectivity
        #[arg(long, value_name = "URL", conflicts_with = "clear")]
        url: Option<String>,
        /// Clear the account's dedicated egress proxy binding
        #[arg(long, conflicts_with = "url")]
        clear: bool,
        /// Require this ISO-3166 alpha-2 exit country code before launch (e.g. TW, US, JP)
        #[arg(long, value_name = "ISO_CODE", conflicts_with = "clear_country")]
        country: Option<String>,
        /// Disable and clear the pre-launch exit country check
        #[arg(long = "clear-country", conflicts_with = "country")]
        clear_country: bool,
    },
    /// Set a saved Codex display alias. Pass an empty string to clear it.
    Alias { account_id: String, alias: String },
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
    /// Pin saved Codex accounts so they stay at the top in account pickers
    Pin {
        #[arg(required = true, value_name = "ACCOUNT_ID")]
        account_ids: Vec<String>,
    },
    /// Remove the pin from saved Codex accounts
    Unpin {
        #[arg(required = true, value_name = "ACCOUNT_ID")]
        account_ids: Vec<String>,
    },
    /// List Codex account groups
    Groups,
    /// Change Codex account group membership
    Group {
        #[command(subcommand)]
        command: AccountGroupCommand,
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
    /// Start a Codex test (benchmark or model fingerprint) and return the new batch immediately
    Start {
        /// Saved Codex account IDs to test (optional for provider-only fingerprint tests)
        #[arg(value_name = "ACCOUNT_ID")]
        account_ids: Vec<String>,
        /// Test mode: benchmark (default) or fingerprint
        #[arg(long, value_enum, default_value_t = PelicanMode::Benchmark)]
        mode: PelicanMode,
        /// Prompt sent to every tested account (benchmark only)
        #[arg(long)]
        prompt: Option<String>,
        /// Model ID for the test, for example gpt-6.3-astra (required for accounts)
        #[arg(long)]
        model: Option<String>,
        /// Reasoning effort accepted by the model (required in benchmark mode)
        #[arg(long)]
        effort: Option<String>,
        /// Number of targets tested at the same time
        #[arg(long, default_value_t = 3)]
        concurrency: usize,
        /// Use rendered prompt images in fingerprint mode
        #[arg(long)]
        fingerprint_image: bool,
        /// Enable the differential tokenizer probe in fingerprint mode
        #[arg(long)]
        fingerprint_tokenizer: bool,
        /// Saved model provider target as PROVIDER_ID:API_KEY_ID:MODEL (fingerprint mode; repeatable)
        #[arg(long = "provider-target", value_name = "PROVIDER_ID:API_KEY_ID:MODEL")]
        provider_targets: Vec<PelicanProviderTargetArg>,
    },
    /// List saved model-provider targets available to model fingerprint tests
    Providers,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum PelicanMode {
    Benchmark,
    Fingerprint,
}

#[derive(Clone, Debug)]
pub struct PelicanProviderTargetArg(PelicanProviderTarget);

impl std::str::FromStr for PelicanProviderTargetArg {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut parts = value.splitn(3, ':');
        let provider_id = parts.next().unwrap_or_default().trim();
        let api_key_id = parts.next().unwrap_or_default().trim();
        let model = parts.next().unwrap_or_default().trim();
        if provider_id.is_empty() || api_key_id.is_empty() || model.is_empty() {
            return Err("expected PROVIDER_ID:API_KEY_ID:MODEL".into());
        }
        Ok(Self(PelicanProviderTarget {
            provider_id: provider_id.to_string(),
            api_key_id: api_key_id.to_string(),
            model: model.to_string(),
        }))
    }
}

pub(crate) fn parse_pelican_mode(value: Option<&str>) -> Result<PelicanMode, String> {
    match value
        .unwrap_or("benchmark")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "benchmark" => Ok(PelicanMode::Benchmark),
        "fingerprint" => Ok(PelicanMode::Fingerprint),
        other => Err(format!(
            "invalid mode {other:?}; expected benchmark or fingerprint"
        )),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn pelican_start_operation(
    mode: PelicanMode,
    account_ids: Vec<String>,
    provider_targets: Vec<PelicanProviderTarget>,
    prompt: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    concurrency: usize,
    fingerprint_image: bool,
    fingerprint_tokenizer: bool,
) -> Result<Operation, String> {
    let provider_targets = provider_targets
        .into_iter()
        .map(|target| PelicanProviderTarget {
            provider_id: target.provider_id.trim().to_string(),
            api_key_id: target.api_key_id.trim().to_string(),
            model: target.model.trim().to_string(),
        })
        .collect::<Vec<_>>();
    for target in &provider_targets {
        if target.provider_id.is_empty()
            || target.api_key_id.is_empty()
            || target.model.is_empty()
            || target.model.len() > 200
        {
            return Err(
                "provider targets require non-empty provider ID, API key ID and model (max 200)"
                    .into(),
            );
        }
    }
    let model = model.unwrap_or_default();
    let effort = effort.unwrap_or_default();
    match mode {
        PelicanMode::Benchmark => {
            if !provider_targets.is_empty() {
                return Err("--provider-target requires --mode fingerprint".into());
            }
            if fingerprint_image || fingerprint_tokenizer {
                return Err("fingerprint options require --mode fingerprint".into());
            }
            if account_ids.is_empty() {
                return Err("at least one account ID is required".into());
            }
            let prompt = prompt.unwrap_or_default();
            if prompt.trim().is_empty() {
                return Err("--prompt is required in benchmark mode".into());
            }
            if model.trim().is_empty() {
                return Err("--model is required in benchmark mode".into());
            }
            if effort.trim().is_empty() {
                return Err("--effort is required in benchmark mode".into());
            }
            Ok(Operation::CodexPelicanStart {
                account_ids,
                prompt,
                model,
                effort,
                concurrency,
            })
        }
        PelicanMode::Fingerprint => {
            if account_ids.is_empty() && provider_targets.is_empty() {
                return Err("at least one account ID or --provider-target is required".into());
            }
            if !account_ids.is_empty() && model.trim().is_empty() {
                return Err("--model is required when testing accounts".into());
            }
            Ok(Operation::CodexPelicanFingerprintStart {
                account_ids,
                provider_targets,
                model,
                effort,
                concurrency,
                image: fingerprint_image,
                tokenizer: fingerprint_tokenizer,
            })
        }
    }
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

#[derive(Clone, Deserialize)]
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

/// Special providers need the desktop's existing per-instance projection.
/// Verify the target first, including when the shell inherited a CODEX_HOME.
pub(super) async fn switch_provider(account_id: &str) -> anyhow::Result<()> {
    use cockpit_core::modules::codex_account;
    let server = server_status().await.map_err(|error| {
        anyhow!(
            "{} ({error})",
            message("codex.standaloneSwitchRequiresDesktop")
        )
    })?;
    let profile = match request(server.clone(), Operation::CodexDefaultStatus).await {
        Ok(Outcome::Ok { data }) => data,
        Ok(Outcome::Error { message, .. }) => return Err(anyhow!(message)),
        Err(error) => {
            return Err(anyhow!(
                "{} ({error})",
                message("codex.standaloneSwitchRequiresDesktop")
            ))
        }
    };
    let Some(key) = profile["profileKey"].as_str() else {
        return Err(anyhow!(message("common.automation.hostFeatureUnavailable")));
    };
    let codex_home = codex_account::get_codex_home().map_err(|e| anyhow!(e))?;
    if key != codex_account::profile_key(&codex_home) {
        return Err(anyhow!(message("codex.standaloneProfileMismatch")));
    }
    match request(
        server,
        Operation::Switch {
            platform: AccountPlatform::Codex,
            account_id: account_id.into(),
        },
    )
    .await?
    {
        Outcome::Ok { data } if data["accountId"].as_str() == Some(account_id) => Ok(()),
        Outcome::Ok { .. } => Err(anyhow!(message("codex.standaloneProfileMismatch"))),
        Outcome::Error { message, .. } => Err(anyhow!(message)),
    }
}

pub async fn run_account(command: AccountCommand, json: bool) -> anyhow::Result<()> {
    let importing = matches!(command, AccountCommand::Import { .. });
    let result = call_account(command).await;
    if importing && json {
        let code = match &result {
            Err(error) => Some(error.code),
            Ok(Outcome::Error { code, .. }) => Some(code.as_str()),
            Ok(Outcome::Ok { .. }) => None,
        };
        if let Some(code) = code {
            println!(
                "{}",
                json!({"imported": [], "skipped": [], "errors": [{"code": code}]})
            );
        }
    }
    let outcome = result.map_err(|error| error.detail)?;
    let partial = importing
        && matches!(&outcome, Outcome::Ok { data }
        if data["errors"].as_array().is_some_and(|errors| !errors.is_empty()));
    print_outcome(outcome, json)?;
    if partial {
        return Err(anyhow!(message("common.automation.importErrors")));
    }
    Ok(())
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
        AccountCommand::List {
            platform,
            tags,
            pinned,
        } => {
            let operation = if platform == CODEBUDDY_CN_CLI_TARGET {
                Operation::ListCodebuddyCnCli
            } else {
                Operation::List {
                    platform: parse_platform(&platform)?,
                }
            };
            // Filtering a legacy list without the pin field would silently report zero matches.
            let outcome = if pinned
                && matches!(
                    operation,
                    Operation::List {
                        platform: AccountPlatform::Codex
                    }
                ) {
                request_with_feature(
                    server_status().await?,
                    operation,
                    Some(CODEX_ACCOUNT_PIN_FEATURE),
                )
                .await?
            } else {
                call(operation).await?
            };
            return Ok(filter_account_list_outcome(outcome, &tags, pinned));
        }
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
        AccountCommand::Import {
            mut file_paths,
            no_check,
            group,
            tags,
            proxy,
            country,
        } => {
            for (index, file) in file_paths.iter_mut().enumerate() {
                let invalid = || {
                    RequestError::new(
                        "invalid_file",
                        anyhow!(i18n::translate(
                            &config::get_user_config().language,
                            "common.automation.invalidImportFile",
                            &[("n", &(index + 1).to_string())],
                        )),
                    )
                };
                let path = std::path::absolute(&*file).map_err(|_| invalid())?;
                if !path.is_file() || std::fs::File::open(&path).is_err() {
                    return Err(invalid());
                }
                *file = path.into_os_string().into_string().map_err(|_| invalid())?;
            }
            Operation::CodexAccountImport(CodexAccountImport {
                file_paths,
                no_check,
                group,
                tags,
                proxy,
                country,
            })
        }
        AccountCommand::Proxy {
            account_ids,
            url,
            clear,
            country,
            clear_country,
        } => {
            if url.is_some() && clear {
                return Err(RequestError::new(
                    "invalid_proxy",
                    anyhow!("--url and --clear cannot be used together"),
                ));
            }
            if country.is_some() && clear_country {
                return Err(RequestError::new(
                    "invalid_country",
                    anyhow!("--country and --clear-country cannot be used together"),
                ));
            }
            if url.is_none() && !clear && country.is_none() && !clear_country {
                return Err(RequestError::new(
                    "invalid_request",
                    anyhow!("at least one of --url, --clear, --country, or --clear-country is required"),
                ));
            }
            if url.as_deref().is_some_and(|value| value.trim().is_empty()) {
                return Err(RequestError::new(
                    "invalid_proxy",
                    anyhow!("--url must not be empty"),
                ));
            }
            if country
                .as_deref()
                .is_some_and(|value| value.trim().is_empty())
            {
                return Err(RequestError::new(
                    "invalid_country",
                    anyhow!("--country must not be empty"),
                ));
            }
            Operation::CodexAccountProxyUpdate(CodexAccountProxyUpdate {
                account_ids,
                proxy_url: url,
                clear_proxy: clear,
                expected_country: country,
                clear_country,
            })
        }
        AccountCommand::Alias { account_id, alias } => Operation::CodexAccountAliasUpdate { account_id, alias },
        AccountCommand::Tags {
            account_ids,
            add,
            remove,
        } => Operation::CodexAccountTagsUpdate {
            account_ids,
            add,
            remove,
        },
        AccountCommand::Pin { account_ids } => Operation::CodexAccountPinUpdate {
            account_ids,
            pinned: true,
        },
        AccountCommand::Unpin { account_ids } => Operation::CodexAccountPinUpdate {
            account_ids,
            pinned: false,
        },
        AccountCommand::Groups => Operation::CodexAccountGroupsList,
        AccountCommand::Group { command } => command.into(),
    };
    call(command).await
}

fn filter_account_list_outcome(outcome: Outcome, tags: &[String], pinned_only: bool) -> Outcome {
    if tags.is_empty() && !pinned_only {
        return outcome;
    }
    let Outcome::Ok {
        data: Value::Array(mut items),
    } = outcome
    else {
        return outcome;
    };
    let normalized_tags: HashSet<String> = tags
        .iter()
        .map(|tag| tag.trim().to_lowercase())
        .filter(|tag| !tag.is_empty())
        .collect();
    items.retain(|item| {
        if pinned_only && item.get("pinned").and_then(Value::as_bool) != Some(true) {
            return false;
        }
        normalized_tags.is_empty()
            || item
                .get("tags")
                .and_then(Value::as_array)
                .is_some_and(|account_tags| {
                    account_tags
                        .iter()
                        .filter_map(Value::as_str)
                        .any(|tag| normalized_tags.contains(&tag.trim().to_lowercase()))
                })
    });
    Outcome::Ok {
        data: Value::Array(items),
    }
}

pub async fn run_api_service(command: ApiServiceCommand, json: bool) -> anyhow::Result<()> {
    print_outcome(
        call_api_service(command)
            .await
            .map_err(|error| error.detail)?,
        json,
    )
}

pub async fn run_pelican(command: PelicanCommand, json: bool) -> anyhow::Result<()> {
    let operation = match command {
        PelicanCommand::Start {
            account_ids,
            mode,
            prompt,
            model,
            effort,
            concurrency,
            fingerprint_image,
            fingerprint_tokenizer,
            provider_targets,
        } => pelican_start_operation(
            mode,
            account_ids,
            provider_targets
                .into_iter()
                .map(|target| target.0)
                .collect(),
            prompt,
            model,
            effort,
            concurrency,
            fingerprint_image,
            fingerprint_tokenizer,
        )
        .map_err(anyhow::Error::msg)?,
        PelicanCommand::Providers => Operation::CodexPelicanProviderTargets,
        PelicanCommand::Active => Operation::CodexPelicanActive,
        PelicanCommand::Get { batch_id } => Operation::CodexPelicanGet { batch_id },
        PelicanCommand::History { offset, limit } => {
            Operation::CodexPelicanHistory { offset, limit }
        }
        PelicanCommand::Cancel { batch_id } => Operation::CodexPelicanCancel { batch_id },
    };
    print_outcome(call(operation).await.map_err(|error| error.detail)?, json)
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
    request(server_status().await?, command).await
}

async fn server_status() -> Result<ServerStatus, RequestError> {
    let host_unavailable = |error: anyhow::Error| RequestError::new("host_unavailable", error);
    tokio::task::spawn_blocking(|| {
        let status_path = config::get_server_status_path().map_err(anyhow::Error::msg)?;
        let status = std::fs::read(status_path)
            .with_context(|| message("common.automation.hostUnavailable"))?;
        serde_json::from_slice(&status)
            .with_context(|| message("common.automation.hostUnavailable"))
    })
    .await
    .map_err(|error| host_unavailable(error.into()))?
    .map_err(host_unavailable)
}

async fn request(server: ServerStatus, command: Operation) -> Result<Outcome, RequestError> {
    request_with_feature(server, command, None).await
}

async fn request_with_feature(
    server: ServerStatus,
    command: Operation,
    filter_feature: Option<&str>,
) -> Result<Outcome, RequestError> {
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
    if command
        .required_feature()
        .into_iter()
        .chain(filter_feature)
        .any(|feature| {
            !server
                .automation_features
                .iter()
                .any(|supported| supported == feature)
        })
    {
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

#[cfg(test)]
mod import_tests {
    use super::*;
    use crate::{Cli, Commands};
    use clap::Parser;

    #[test]
    fn parses_codex_import_options_and_defaults_to_local_only() {
        let parse = |args: &[&str]| {
            Cli::try_parse_from(
                ["cockpit-cli", "account", "import"]
                    .into_iter()
                    .chain(args.iter().copied()),
            )
        };
        assert!(parse(&[]).is_err());
        assert!(parse(&["--file"]).is_err());
        assert!(parse(&["--file", "one", "--check"]).is_err());
        assert!(parse(&["--file", "one", "--platform", "cursor"]).is_err());
        let single = parse(&["--file", "one"]).unwrap();
        assert!(matches!(single.command, Some(Commands::Account {
            command: AccountCommand::Import { file_paths, no_check: true, .. },
        }) if file_paths == ["one"]));
        let cli = parse(&[
            "--file",
            "one",
            "two",
            "--file",
            "three",
            "--no-check",
            "--group",
            "team",
            "--tag",
            "a",
            "--tag",
            "b",
            "--proxy",
            "https://proxy.invalid",
            "--country",
            "TW",
            "--json",
        ])
        .unwrap();
        assert!(cli.json);
        let Some(Commands::Account {
            command:
                AccountCommand::Import {
                    file_paths,
                    no_check,
                    group,
                    tags,
                    proxy,
                    country,
                },
        }) = cli.command
        else {
            panic!("expected account import")
        };
        assert_eq!(file_paths, ["one", "two", "three"]);
        assert!(no_check);
        assert_eq!(group.as_deref(), Some("team"));
        assert_eq!(tags, ["a", "b"]);
        assert_eq!(proxy.as_deref(), Some("https://proxy.invalid"));
        assert_eq!(country.as_deref(), Some("TW"));
    }

    #[test]
    fn parses_codex_proxy_options_and_enforces_mutual_exclusion() {
        let parse = |args: &[&str]| {
            Cli::try_parse_from(
                ["cockpit-cli", "account", "proxy"]
                    .into_iter()
                    .chain(args.iter().copied()),
            )
        };
        // Missing account IDs or missing all mutation options must fail.
        assert!(parse(&[]).is_err());
        assert!(parse(&["acc-1"]).is_err());
        assert!(parse(&["--url", "http://proxy.invalid:8080"]).is_err());
        // Mutually exclusive flag pairs must fail.
        assert!(parse(&["acc-1", "--url", "http://proxy.invalid:8080", "--clear"]).is_err());
        assert!(parse(&["acc-1", "--country", "TW", "--clear-country"]).is_err());

        let set_both = parse(&[
            "acc-1",
            "acc-2",
            "--url",
            "socks5://user:pass@proxy.invalid:1080",
            "--country",
            "jp",
            "--json",
        ])
        .unwrap();
        assert!(set_both.json);
        let Some(Commands::Account {
            command:
                AccountCommand::Proxy {
                    account_ids,
                    url,
                    clear,
                    country,
                    clear_country,
                },
        }) = set_both.command
        else {
            panic!("expected account proxy")
        };
        assert_eq!(account_ids, ["acc-1", "acc-2"]);
        assert_eq!(url.as_deref(), Some("socks5://user:pass@proxy.invalid:1080"));
        assert!(!clear);
        assert_eq!(country.as_deref(), Some("jp"));
        assert!(!clear_country);

        let clear_both = parse(&["acc-1", "--clear", "--clear-country"]).unwrap();
        assert!(matches!(
            clear_both.command,
            Some(Commands::Account {
                command: AccountCommand::Proxy {
                    url: None,
                    clear: true,
                    country: None,
                    clear_country: true,
                    ..
                }
            })
        ));

        let country_only = parse(&["acc-1", "--country", "US"]).unwrap();
        assert!(matches!(
            country_only.command,
            Some(Commands::Account {
                command: AccountCommand::Proxy {
                    url: None,
                    clear: false,
                    country: Some(ref code),
                    clear_country: false,
                    ..
                }
            }) if code == "US"
        ));
    }

    #[tokio::test]
    async fn account_proxy_fails_closed_on_legacy_host_without_proxy_feature() {
        let legacy_host = ServerStatus {
            ws_port: 1,
            auth_token: "test-token".into(),
            automation_version: VERSION,
            automation_switch_targets: Vec::new(),
            automation_query_targets: Vec::new(),
            automation_features: vec!["codex_account_import_v1".into()],
        };
        let error = request(
            legacy_host.clone(),
            Operation::CodexAccountProxyUpdate(CodexAccountProxyUpdate {
                account_ids: vec!["acc-1".into()],
                proxy_url: Some("http://proxy.invalid:8080".into()),
                clear_proxy: false,
                expected_country: None,
                clear_country: false,
            }),
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, "unsupported_host_feature");

        let import_country_error = request(
            legacy_host,
            Operation::CodexAccountImport(CodexAccountImport {
                file_paths: vec!["one.json".into()],
                no_check: true,
                group: None,
                tags: Vec::new(),
                proxy: None,
                country: Some("TW".into()),
            }),
        )
        .await
        .unwrap_err();
        assert_eq!(import_country_error.code, "unsupported_host_feature");

        let empty_url = call_account(AccountCommand::Proxy {
            account_ids: vec!["acc-1".into()],
            url: Some("   ".into()),
            clear: false,
            country: None,
            clear_country: false,
        })
        .await
        .unwrap_err();
        assert_eq!(empty_url.code, "invalid_proxy");

        let empty_country = call_account(AccountCommand::Proxy {
            account_ids: vec!["acc-1".into()],
            url: None,
            clear: false,
            country: Some("  ".into()),
            clear_country: false,
        })
        .await
        .unwrap_err();
        assert_eq!(empty_country.code, "invalid_country");
    }
}
