//! Versioned account automation commands used by the desktop host and CLI.

use serde::{Deserialize, Serialize};
use serde_json::Value;

macro_rules! platforms {
    ($($(#[$attribute:meta])* $variant:ident => $name:literal),+ $(,)?) => {
        #[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
        pub enum AccountPlatform {
            $($(#[$attribute])* #[serde(rename = $name)] $variant),+
        }

        impl AccountPlatform {
            pub const ALL: &'static [Self] = &[$($(#[$attribute])* Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $($(#[$attribute])* Self::$variant => $name),+ }
            }
        }
    };
}

platforms! {
    Antigravity => "antigravity",
    AntigravityIde => "antigravity_ide",
    #[cfg(target_os = "macos")]
    GeminiDesktop => "gemini_desktop",
    T3Code => "t3code",
    Codex => "codex",
    Claude => "claude_manager",
    Zed => "zed",
    Copilot => "github-copilot",
    Windsurf => "windsurf",
    Kiro => "kiro",
    Cursor => "cursor",
    Grok => "grok",
    Codebuddy => "codebuddy",
    CodebuddyCn => "codebuddy_cn",
    Qoder => "qoder",
    QoderCn => "qoder_cn",
    Zcode => "zcode",
    Trae => "trae",
    TraeSolo => "trae_solo",
    TraeCn => "trae_cn",
    TraeSoloCn => "trae_solo_cn",
    Workbuddy => "workbuddy",
    WorkbuddyAi => "workbuddy_ai",
    Minimax => "minimaxcode",
}

pub const VERSION: u32 = 1;
pub const REQUEST_TYPE: &str = "request.automation";
pub const RESPONSE_TYPE: &str = "response.automation";
pub const CODEBUDDY_CN_CLI_TARGET: &str = "codebuddy_cn_cli";
pub const CLIENT_ACTIONS_FEATURE: &str = "client_actions_v1";
pub const PELICAN_TESTS_FEATURE: &str = "pelican_tests_v1";
pub const PELICAN_FINGERPRINT_FEATURE: &str = "pelican_fingerprint_v1";
pub const CODEX_ACCOUNT_ORGANIZATION_FEATURE: &str = "codex_account_organization_v1";
pub const CODEX_ACCOUNT_ALIAS_FEATURE: &str = "codex_account_alias_v1";
pub const CODEX_ACCOUNT_PIN_FEATURE: &str = "codex_account_pin_v1";
pub const CODEX_ACCOUNT_IMPORT_FEATURE: &str = "codex_account_import_v1";
pub const CODEX_ACCOUNT_PROXY_FEATURE: &str = "codex_account_proxy_v1";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodexAccountImport {
    pub file_paths: Vec<String>,
    pub no_check: bool,
    pub group: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub proxy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
}

impl std::fmt::Debug for CodexAccountImport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodexAccountImport")
            .field("files", &self.file_paths.len())
            .field("proxy_configured", &self.proxy.is_some())
            .field("country", &self.country)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodexAccountProxyUpdate {
    pub account_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_url: Option<String>,
    #[serde(default)]
    pub clear_proxy: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_country: Option<String>,
    #[serde(default)]
    pub clear_country: bool,
}

impl std::fmt::Debug for CodexAccountProxyUpdate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodexAccountProxyUpdate")
            .field("accounts", &self.account_ids.len())
            .field("proxy_configured", &self.proxy_url.is_some())
            .field("clear_proxy", &self.clear_proxy)
            .field("expected_country", &self.expected_country)
            .field("clear_country", &self.clear_country)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PelicanProviderTarget {
    pub provider_id: String,
    pub api_key_id: String,
    pub model: String,
}

impl AccountPlatform {
    fn requires_client_actions(self) -> bool {
        match self {
            #[cfg(target_os = "macos")]
            Self::GeminiDesktop => true,
            Self::T3Code => true,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Operation {
    Health,
    Platforms,
    List {
        platform: AccountPlatform,
    },
    ListCodebuddyCnCli,
    Quota {
        platform: AccountPlatform,
        account_id: String,
        #[serde(default)]
        refresh: bool,
    },
    CodebuddyCnCliQuota {
        account_id: String,
        #[serde(default)]
        refresh: bool,
    },
    Switch {
        platform: AccountPlatform,
        account_id: String,
    },
    SwitchAndStart {
        platform: AccountPlatform,
        account_id: String,
    },
    CodexDefaultStatus,
    T3CodeInstances,
    T3CodeProviders {
        t3_instance_id: Option<String>,
        driver: Option<String>,
    },
    T3CodeSwitchProvider {
        t3_instance_id: Option<String>,
        driver: String,
        provider_instance_id: Option<String>,
        account_id: String,
    },
    LaunchCodebuddyCnCli {
        account_id: String,
    },
    ApiMembers,
    ApiAdd {
        account_ids: Vec<String>,
    },
    ApiRemove {
        account_ids: Vec<String>,
    },
    CodexPelicanStart {
        account_ids: Vec<String>,
        prompt: String,
        model: String,
        effort: String,
        concurrency: usize,
    },
    CodexPelicanFingerprintStart {
        account_ids: Vec<String>,
        provider_targets: Vec<PelicanProviderTarget>,
        model: String,
        effort: String,
        concurrency: usize,
        image: bool,
        tokenizer: bool,
    },
    CodexPelicanProviderTargets,
    CodexPelicanActive,
    CodexPelicanGet {
        batch_id: String,
    },
    CodexPelicanHistory {
        #[serde(default)]
        offset: usize,
        #[serde(default = "default_pelican_history_limit")]
        limit: usize,
    },
    CodexPelicanCancel {
        batch_id: String,
    },
    CodexAccountImport(CodexAccountImport),
    CodexAccountProxyUpdate(CodexAccountProxyUpdate),
    CodexAccountAliasUpdate { account_id: String, alias: String },
    CodexAccountTagsUpdate {
        account_ids: Vec<String>,
        add: Vec<String>,
        remove: Vec<String>,
    },
    CodexAccountPinUpdate {
        account_ids: Vec<String>,
        pinned: bool,
    },
    CodexAccountGroupsList,
    CodexAccountGroupAdd {
        group: String,
        account_ids: Vec<String>,
    },
    CodexAccountGroupRemove {
        group: String,
        account_ids: Vec<String>,
    },
    CodexAccountGroupMove {
        from_group: String,
        to_group: String,
        account_ids: Vec<String>,
    },
}

fn default_pelican_history_limit() -> usize {
    20
}

impl Operation {
    pub fn required_feature(&self) -> Option<&'static str> {
        match self {
            Self::Health
            | Self::SwitchAndStart { .. }
            | Self::CodexDefaultStatus
            | Self::T3CodeInstances
            | Self::T3CodeProviders { .. }
            | Self::T3CodeSwitchProvider { .. } => Some(CLIENT_ACTIONS_FEATURE),
            Self::List { platform }
            | Self::Quota { platform, .. }
            | Self::Switch { platform, .. } => platform
                .requires_client_actions()
                .then_some(CLIENT_ACTIONS_FEATURE),
            Self::CodexPelicanStart { .. }
            | Self::CodexPelicanActive
            | Self::CodexPelicanGet { .. }
            | Self::CodexPelicanHistory { .. }
            | Self::CodexPelicanCancel { .. } => Some(PELICAN_TESTS_FEATURE),
            Self::CodexPelicanFingerprintStart { .. } | Self::CodexPelicanProviderTargets => {
                Some(PELICAN_FINGERPRINT_FEATURE)
            }
            Self::CodexAccountImport(request) => Some(if request.country.is_some() {
                CODEX_ACCOUNT_PROXY_FEATURE
            } else {
                CODEX_ACCOUNT_IMPORT_FEATURE
            }),
            Self::CodexAccountProxyUpdate(_) => Some(CODEX_ACCOUNT_PROXY_FEATURE),
            Self::CodexAccountAliasUpdate { .. } => Some(CODEX_ACCOUNT_ALIAS_FEATURE),
            Self::CodexAccountTagsUpdate { .. }
            | Self::CodexAccountGroupsList
            | Self::CodexAccountGroupAdd { .. }
            | Self::CodexAccountGroupRemove { .. }
            | Self::CodexAccountGroupMove { .. } => Some(CODEX_ACCOUNT_ORGANIZATION_FEATURE),
            Self::CodexAccountPinUpdate { .. } => Some(CODEX_ACCOUNT_PIN_FEATURE),
            _ => None,
        }
    }
}

#[cfg(test)]
mod pin_tests {
    use super::*;

    #[test]
    fn codex_alias_update_keeps_explicit_clear_and_checks_host_support() {
        let command = Operation::CodexAccountAliasUpdate { account_id: "a".into(), alias: String::new() };
        assert_eq!(serde_json::to_value(&command).unwrap(), serde_json::json!({
            "operation":"codex_account_alias_update", "accountId":"a", "alias":""
        }));
        assert_eq!(command.required_feature(), Some(CODEX_ACCOUNT_ALIAS_FEATURE));
    }

    #[test]
    fn codex_pin_update_serializes_and_requires_pin_feature() {
        let operation = Operation::CodexAccountPinUpdate {
            account_ids: vec!["account-1".into()],
            pinned: true,
        };
        assert_eq!(
            serde_json::to_value(&operation).unwrap(),
            serde_json::json!({
                "operation": "codex_account_pin_update",
                "accountIds": ["account-1"],
                "pinned": true
            })
        );
        assert_eq!(
            operation.required_feature(),
            Some(CODEX_ACCOUNT_PIN_FEATURE)
        );
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub version: u32,
    pub request_id: String,
    pub auth_token: String,
    pub command: Operation,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Request")
            .field("version", &self.version)
            .field("request_id", &self.request_id)
            .field("command", &self.command)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub version: u32,
    pub request_id: String,
    #[serde(flatten)]
    pub outcome: Outcome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Outcome {
    Ok { data: Value },
    Error { code: String, message: String },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn codex_account_import_round_trips_without_logging_options() {
        let request = json!({
            "operation": "codex_account_import",
            "filePaths": ["one.json", "two.json"],
            "noCheck": true, "tags": ["one", "two"], "group": "g1",
            "proxy": "https://proxy.invalid"
        });
        let command: Operation = serde_json::from_value(request.clone()).unwrap();
        assert_eq!(
            command.required_feature(),
            Some(CODEX_ACCOUNT_IMPORT_FEATURE)
        );
        assert_eq!(serde_json::to_value(&command).unwrap(), request);
        assert!(!format!("{command:?}").contains("proxy.invalid"));
        let mut with_country = request.clone();
        with_country["country"] = json!("TW");
        let country_command: Operation = serde_json::from_value(with_country.clone()).unwrap();
        assert_eq!(
            country_command.required_feature(),
            Some(CODEX_ACCOUNT_PROXY_FEATURE)
        );
        assert_eq!(serde_json::to_value(&country_command).unwrap(), with_country);
        assert!(!format!("{country_command:?}").contains("proxy.invalid"));
        let mut invalid = request;
        invalid["platform"] = json!("cursor");
        assert!(serde_json::from_value::<Operation>(invalid).is_err());
    }

    #[test]
    fn codex_account_proxy_update_round_trips_denies_unknown_fields_and_hides_credentials() {
        let secret = "https://secret-user:super-secret-pass@proxy.invalid:8443";
        let request = json!({
            "operation": "codex_account_proxy_update",
            "accountIds": ["acc-1", "acc-2"],
            "proxyUrl": secret,
            "clearProxy": false,
            "expectedCountry": "TW",
            "clearCountry": false
        });
        let command: Operation = serde_json::from_value(request.clone()).unwrap();
        assert_eq!(
            command.required_feature(),
            Some(CODEX_ACCOUNT_PROXY_FEATURE)
        );
        assert_eq!(serde_json::to_value(&command).unwrap(), request);
        let debug_text = format!("{command:?}");
        assert!(!debug_text.contains("secret-user"));
        assert!(!debug_text.contains("super-secret-pass"));
        assert!(!debug_text.contains("proxy.invalid"));
        assert!(debug_text.contains("proxy_configured: true"));

        let clear_only = json!({
            "operation": "codex_account_proxy_update",
            "accountIds": ["acc-1"],
            "clearProxy": true,
            "clearCountry": true
        });
        let clear_command: Operation = serde_json::from_value(clear_only).unwrap();
        assert_eq!(
            clear_command.required_feature(),
            Some(CODEX_ACCOUNT_PROXY_FEATURE)
        );

        let mut invalid = request;
        invalid["unexpectedField"] = json!(true);
        assert!(serde_json::from_value::<Operation>(invalid).is_err());
    }

    #[test]
    fn pelican_fingerprint_operations_require_their_feature() {
        let operation = Operation::CodexPelicanFingerprintStart {
            account_ids: vec!["account-1".into()],
            provider_targets: vec![PelicanProviderTarget {
                provider_id: "provider-1".into(),
                api_key_id: "key-1".into(),
                model: "model-1".into(),
            }],
            model: "gpt-6.3-astra".into(),
            effort: "medium".into(),
            concurrency: 4,
            image: true,
            tokenizer: true,
        };
        assert_eq!(
            operation.required_feature(),
            Some(PELICAN_FINGERPRINT_FEATURE)
        );
        assert_eq!(
            serde_json::to_value(&operation).unwrap(),
            json!({
                "operation": "codex_pelican_fingerprint_start",
                "accountIds": ["account-1"],
                "providerTargets": [{
                    "providerId": "provider-1",
                    "apiKeyId": "key-1",
                    "model": "model-1"
                }],
                "model": "gpt-6.3-astra",
                "effort": "medium",
                "concurrency": 4,
                "image": true,
                "tokenizer": true
            })
        );
        assert_eq!(
            Operation::CodexPelicanProviderTargets.required_feature(),
            Some(PELICAN_FINGERPRINT_FEATURE)
        );
        assert_eq!(
            Operation::CodexPelicanStart {
                account_ids: vec!["account-1".into()],
                prompt: "test".into(),
                model: "gpt-6.3-astra".into(),
                effort: "low".into(),
                concurrency: 1,
            }
            .required_feature(),
            Some(PELICAN_TESTS_FEATURE)
        );
    }
}
