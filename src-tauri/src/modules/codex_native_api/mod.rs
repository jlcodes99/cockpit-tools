//! Native, in-process Responses API. The host owns accounts and policy; this module owns transport.
//!
//! Wire baseline: openai/codex f82e36592278a0a782fb0d0fc97e5fa10e832ac2.
//! See core/src/client.rs, core/src/responses_metadata.rs and
//! core/tests/suite/prompt_cache_key.rs in that revision. Session cache routing,
//! logical thread identities and server-issued continuation state are distinct.
mod agent_communication;
mod account_installation;
mod auxiliary;
pub(crate) mod anthropic;
mod anthropic_code_mode;
mod anthropic_compact;
mod anthropic_search;
mod anthropic_search_cache;
mod anthropic_models;
mod blocking;
mod capabilities;
mod bootstrap;
mod compaction_tools_cache;
mod chat;
mod chat_upstream;
mod chatgpt_plan_request;
mod chatgpt_plan_wire;
pub(super) mod chatgpt_plan_tools;
mod client_tool_discovery;
mod codex_wire;
mod codex_hosted_images;
mod codex_cpa_wire;
mod compat;
mod compat_http;
mod compat_options;
mod connection_error;
pub mod contract;
pub(crate) mod desktop_effort;
pub mod continuity_bridge;
pub mod diagnostics;
mod deadline;
mod edge;
mod events;
pub(super) mod provider_test_stream;
mod event_documents;
pub(crate) mod execution;
pub(crate) mod gpt_thinking;
pub(crate) mod grok_thinking;
mod grok_errors;
mod grok_wire;
mod http;
mod acp_completed_history;
pub(crate) mod workbuddy_cli;
#[cfg(test)]
mod workbuddy_cli_live_tests;
mod workbuddy_delegate;
mod antigravity_acp;
mod antigravity_session;
pub(crate) mod acp_local_history;
pub(crate) mod acp_activity;
pub(crate) mod acp_runtime;
mod acp_stream;
mod acp_content;
mod acp_usage;
mod acp_handoff_usage;
mod acp_recovery;
mod acp_prompt;
mod acp_updates;
mod workbuddy_delegate_protocol;
mod workbuddy_delegate_runtime;
mod http_compression;
pub mod identity;
mod images;
pub(crate) mod large_upload;
#[cfg(test)]
mod large_upload_http_tests;
#[cfg(test)]
mod top_p_observation_tests;
mod lifecycle;
mod delivery;
mod mapping;
mod multi_agent_compat;
mod multi_agent_transport;
mod native_chat;
mod network_recovery;
mod opencode_go;
mod official_fallback;
mod opencode_session;
mod output_error;
mod output_items;
mod output_usage;
pub(crate) mod overload;
mod protocol_thinking;
pub mod recovery;
mod quota_exhaustion;
pub mod rate_limits;
mod request_body;
mod request_compat;
mod encrypted_reasoning;
mod request_metrics;
mod reasoning_diagnostics;
mod request_upload;
mod response_wire;
mod response_product;
mod replay_wire;
mod responses_custom_results;
mod responses_host_results;
mod responses_http_input;
mod deepseek_responses;
mod responses_tool_history;
mod retry;
mod stream_recovery;
mod reasoning_policy;
mod server;
mod token_count;
mod transport;
pub(crate) mod transient_rate_limit;
mod upstream;
pub(crate) mod upstream_errors;
mod websocket;
mod websocket_io;

pub use server::{start, Handle, Options};
pub(crate) use server::start_with_acp;
pub(crate) use agent_communication::ProtectedCalls;
pub(crate) use workbuddy_delegate::{
    antigravity_delegate_catalog,
    standalone_workbuddy_catalog,
    workbuddy_delegate_catalog_for_model, workbuddy_delegate_catalog_for_source,
};

// Direct wakeup requests use the same transport as the native API.
pub(crate) fn decode_upstream_response(
    response: reqwest::Response,
) -> Result<reqwest::Response, String> {
    http_compression::decode_response(response).map_err(|error| error.message)
}
