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
#[cfg(test)]
mod capability_fallback_http_tests;
mod bootstrap;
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
#[cfg(test)]
mod connect_recovery_http_tests;
pub mod contract;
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
mod workbuddy_acp;
mod workbuddy_delegate;
mod workbuddy_delegate_protocol;
mod workbuddy_delegate_runtime;
mod http_compression;
pub mod identity;
mod images;
mod lifecycle;
mod mapping;
mod multi_agent_compat;
mod multi_agent_transport;
#[cfg(test)]
mod legacy_agent_wire_tests;
#[cfg(test)]
mod multi_agent_lifecycle_http_tests;
#[cfg(test)]
mod tls_recovery_http_tests;
mod native_chat;
mod network_recovery;
mod opencode_go;
#[cfg(test)]
mod opencode_go_http_tests;
mod official_fallback;
#[cfg(test)]
mod official_fallback_http_tests;
mod opencode_session;
mod output_error;
mod output_items;
mod output_usage;
pub(crate) mod overload;
pub mod recovery;
mod quota_exhaustion;
pub mod rate_limits;
mod request_body;
mod request_compat;
mod encrypted_reasoning;
mod request_metrics;
mod request_upload;
mod response_wire;
mod replay_wire;
mod responses_custom_results;
mod responses_host_results;
mod responses_http_input;
mod deepseek_responses;
mod responses_tool_history;
mod retry;
mod stream_recovery;
#[cfg(all(test, target_os = "windows"))]
mod stream_recovery_cli_tests;
#[cfg(test)]
mod stream_recovery_http_tests;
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
pub(crate) use workbuddy_delegate::{
    workbuddy_delegate_catalog_for_model, workbuddy_delegate_catalog_for_source,
};

#[cfg(test)]
pub(crate) use compat::ollama_show as compat_catalog_show_for_test;

#[cfg(test)]
mod edge_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod diagnostic_identity_http_tests;

#[cfg(test)]
mod catalog_deadline_tests;

#[cfg(test)]
mod agent_communication_http_tests;

#[cfg(test)]
mod context_rebuild_http_tests;

#[cfg(test)]
mod http_checkpoint_tests;

#[cfg(test)]
mod agent_communication_plaintext_tests;

#[cfg(test)]
mod grok_tool_search_http_tests;
#[cfg(test)]
mod grok_error_http_tests;

#[cfg(test)]
mod live_acceptance_tests;
#[cfg(test)]
pub(crate) mod live_protocol;

#[cfg(test)]
mod chatgpt_plan_http_tests;

#[cfg(test)]
mod chatgpt_plan_continuation_tests;
