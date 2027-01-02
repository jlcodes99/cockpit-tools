// Codex 账号模块统一入口。
// 各业务分片只在完整顶层 item 之间切开，并通过 include! 保持同一模块作用域，
// 因此调用方无需改变，启动、切号、刷新、重新授权和导入行为保持一致。
include!("codex_account_provider.rs");
include!("codex_account_model_vision.rs");
include!("codex_account_grok_provider.rs");
include!("codex_account_zcode_provider.rs");
include!("codex_account_workbuddy_provider.rs");
include!("codex_account_check.rs");
include!("codex_account_model_retirement.rs");
include!("codex_account_model_reasoning.rs");
include!("codex_account_model_catalog.rs");
include!("codex_account_official_model_sync.rs");
include!("codex_account_context_management.rs");
include!("codex_account_model_instructions.rs");
include!("codex_account_subagent_defaults.rs");
include!("codex_account_storage_locks.rs");
include!("codex_account_token_refresh.rs");
include!("codex_account_revoked_access.rs");
#[path = "codex_account_routing_cache.rs"]
mod routing_cache;
include!("codex_account_index.rs");
#[path = "codex_account_discovery.rs"]
mod discovery;
include!("codex_account_quota_sync.rs");
include!("codex_account_lifecycle.rs");
include!("codex_account_chatgpt_plan.rs");
include!("codex_account_recycle_bin.rs");
include!("codex_account_authority_sync.rs");
#[cfg(target_os = "windows")]
use crate::modules::codex_config_format::read_codex_config_doc_from_str as parse_windows_credentials_config;
include!("codex_account_windows_auth_store.rs");
#[path = "../../../crates/cockpit-core/src/modules/codex_login_metadata.rs"]
mod codex_login_metadata;
#[path = "../../../crates/cockpit-core/src/modules/codex_reauth_identity.rs"]
mod reauth_identity;
include!("codex_account_projection.rs");
include!("codex_account_runtime_switch.rs");
include!("codex_account_import.rs");

#[cfg(test)]
#[path = "codex_ssh_relay_projection_tests.rs"]
mod ssh_relay_projection_tests;

#[cfg(test)]
#[path = "codex_account_api_service_switch_tests.rs"]
mod api_service_switch_tests;

include!("codex_account_mutations_quota.rs");
#[path = "codex_switch_order.rs"]
mod switch_order;
