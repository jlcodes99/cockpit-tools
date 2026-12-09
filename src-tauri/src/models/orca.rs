use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::models::quota::QuotaSummaryGroup;
use crate::models::t3code::{T3CodeBindableAccountView, T3CodeQuotaWindowView};
use crate::modules::codex_provider_pool_quota::ProviderPoolQuota;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrcaCodexSwitchConsent {
    pub account_id: String,
    pub remember: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OrcaEnvVar {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrcaAgentRuntimeOverrideView {
    pub driver: String,
    pub orca_agent_id: String,
    #[serde(default)]
    pub command_override: String,
    #[serde(default)]
    pub extra_args: String,
    #[serde(default)]
    pub extra_env: Vec<OrcaEnvVar>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrcaProviderBindingView {
    pub binding_id: String,
    pub driver: String,
    pub orca_agent_id: String,
    pub integration_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_slot_group: Option<String>,
    pub display_name: String,
    pub is_active_default: bool,
    pub bound_account_id: String,
    pub bound_account_email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_account_display_name: Option<String>,
    pub bound_account_plan: String,
    pub bound_is_api_service: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_account_workspace_id: Option<String>,
    pub bound_updated_at: i64,
    pub applied_live: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orca_account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapper_path: Option<String>,
    pub cli_installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
    #[serde(default)]
    pub windows: Vec<T3CodeQuotaWindowView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_summary_groups: Option<Vec<QuotaSummaryGroup>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_quota: Option<ProviderPoolQuota>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrcaNativeSettingsView {
    pub agent_default_surface: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_tui_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_language: Option<String>,
    pub runtime_connected: bool,
    pub orca_running: bool,
    pub orca_installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orca_executable_path: Option<String>,
    pub user_data_dir: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrcaNativeSettingsPatch {
    #[serde(default)]
    pub agent_default_surface: Option<String>,
    #[serde(default)]
    pub default_tui_agent: Option<Option<String>>,
    #[serde(default)]
    pub ui_language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrcaWorkspaceView {
    pub user_data_dir: String,
    pub orca_running: bool,
    pub runtime_connected: bool,
    pub orca_installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orca_executable_path: Option<String>,
    pub bindings: Vec<OrcaProviderBindingView>,
    pub runtime_overrides: HashMap<String, OrcaAgentRuntimeOverrideView>,
    pub codex_accounts: Vec<T3CodeBindableAccountView>,
    pub codex_unverified_count: usize,
    pub antigravity_accounts: Vec<T3CodeBindableAccountView>,
    pub claude_accounts: Vec<T3CodeBindableAccountView>,
    pub extra_accounts: HashMap<String, Vec<T3CodeBindableAccountView>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrcaSwitchView {
    pub workspace: OrcaWorkspaceView,
    pub applied_live: bool,
    pub restart_required: bool,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrcaLocalImportResult {
    pub imported_codex_count: usize,
    pub skipped_codex_count: usize,
    pub imported_claude_count: usize,
    pub skipped_claude_count: usize,
    #[serde(default)]
    pub errors: Vec<String>,
}
