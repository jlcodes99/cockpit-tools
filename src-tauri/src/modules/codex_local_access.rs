// Codex Local Access 统一入口。
// 业务分片只在完整顶层 item 之间切开，通过 include! 保持同一模块作用域；
// 调用方、网关生命周期、请求转换和账号池行为均与拆分前一致。
include!("codex_local_access_foundation.rs");
include!("codex_local_access_budget.rs");
#[path = "codex_local_access_budget_storage.rs"]
mod budget_storage;
use budget_storage::{persist_key_budget, save_collection_key_usage_to_path};
include!("codex_local_access_quota_reserve.rs");
include!("codex_local_access_quota_cooldown.rs");
include!("codex_local_access_request_transform.rs");
include!("codex_local_access_historical_pricing.rs");
include!("codex_local_access_routing_pricing.rs");
include!("codex_local_access_request_logs.rs");
include!("codex_local_access_connection_source.rs");
include!("codex_local_access_request_diagnostics.rs");
include!("codex_local_access_overload.rs");
include!("codex_local_access_request_diagnostics_poll.rs");
include!("codex_local_access_profile_takeover.rs");
#[path = "codex_local_access_wsl.rs"]
pub(super) mod wsl;
include!("codex_local_access_compaction.rs");

fn native_remote_compaction_allowed(account: &CodexAccount, upstream: &str) -> bool {
    !codex_account::is_deepseek_account(account)
        && !codex_protocol::is_deepseek_model(upstream)
}
include!("codex_local_access_takeover_maintenance.rs");
include!("codex_local_access_sidecar_config.rs");
include!("codex_local_access_automatic_routing.rs");
include!("codex_local_access_injection_display.rs");
include!("codex_local_access_sidecar_runtime.rs");
include!("codex_local_access_pool_diagnostics.rs");
include!("codex_local_access_collection.rs");
include!("codex_local_access_named_pools.rs");
include!("codex_local_access_image_sources.rs");
include!("codex_local_access_image_model_catalog.rs");
include!("codex_local_access_model_config_transfer.rs");
include!("codex_local_access_account_references.rs");
include!("codex_local_access_key_recovery.rs");
include!("codex_local_access_sidecar_retirement.rs");
include!("codex_local_access_gateway_runtime.rs");
include!("codex_local_access_native.rs");
#[path = "codex_local_access_notices.rs"]
mod switch_notices;
include!("codex_local_access_native_usage.rs");
include!("codex_local_access_native_catalog.rs");
include!("codex_local_access_continuity.rs");
include!("codex_local_access_sidecar_continuity.rs");
include!("codex_local_access_native_transport.rs");
include!("codex_local_access_direct_identity.rs");
include!("codex_local_access_official_background.rs");
include!("codex_local_access_native_routes.rs");
#[cfg(test)]
pub(crate) use native_owner_quota_tests::isolated_owner_test_dir;
include!("codex_local_access_workbuddy_delegate.rs");
include!("codex_local_access_acp_launch.rs");
include!("codex_local_access_acp_recovery.rs");
include!("codex_local_access_acp_desktop.rs");
#[path = "codex_local_access_acp_windows.rs"]
mod acp_windows;
include!("codex_local_access_antigravity_acp.rs");
include!("codex_local_access_antigravity_api.rs");
include!("codex_local_access_workbuddy_delegate_revocation.rs");
include!("codex_local_access_native_capability.rs");
include!("codex_local_access_native_images.rs");
include!("codex_local_access_native_diagnostics.rs");
include!("codex_local_access_remote_protocol.rs");
include!("codex_local_access_remote_catalog.rs");
include!("codex_local_access_remote_analytics.rs");
include!("codex_local_access_remote_analytics_query.rs");
include!("codex_local_access_remote_session.rs");
#[path = "codex_local_access_mixed_catalog.rs"]
mod mixed_catalog;
include!("codex_local_access_native_profiles.rs");
include!("codex_local_access_service_tier_control.rs");
include!("codex_local_access_provider_gateway.rs");
include!("codex_local_access_provider_lifecycle.rs");
include!("codex_local_access_provider_auth_sync.rs");
include!("codex_local_access_instance_gateways.rs");
include!("codex_local_access_probe_chat.rs");
include!("codex_pelican_transport.rs");
include!("codex_pelican_provider_transport.rs");
include!("codex_local_access_commands.rs");
include!("codex_local_access_claude_code.rs");
include!("codex_local_access_capability_settings.rs");
include!("codex_local_access_member_switch.rs");
include!("codex_local_access_service_members.rs");
include!("codex_local_access_official_members.rs");
include!("codex_local_access_http.rs");

include!("codex_local_access_acp_limits.rs");
include!("codex_local_access_multi_agent_settings.rs");
include!("codex_local_access_native_multi_agent.rs");
