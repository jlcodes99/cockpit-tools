//! Native WorkBuddy ACP account metadata and request headers.
//! The source account remains in encrypted WorkBuddy storage and is loaded only at request time.

use axum::http::HeaderMap;

pub(super) fn delegate_route(
    member: &str,
    model: &str,
) -> Result<super::native_contract::Route, super::native_contract::ServiceError> {
    let account_id = member.to_owned();
    let owner_id = member.to_owned();
    let model = model.to_owned();
    let base_url = "workbuddy-delegate://native";
    // Required by the shared Route shape, but never used as an HTTP transport:
    // the ACP executor loads the latest source account and creates its client.
    let client = reqwest::Client::builder().no_proxy().build().map_err(|_| {
        super::native_error(
            503,
            "workbuddy_unavailable",
            "Unable to prepare WorkBuddy route",
        )
    })?;
    Ok(super::native_contract::Route {
        account_id,
        session_affinity: None,
        continuity_account_id: None,
        owner_id,
        installation_profile: None,
        transport_identity: None,
        official_authorization_revision: None,
        official_registration_id: None,
        client_tool_search: None,
        official_fallback_registration_id: None,
        official_fallback_authorization_revision: None,
        authorization_scope_fingerprint: None,
        official_fallback_failure: None,
        base_url: base_url.to_string(),
        model,
        // No source token (or fabricated OpenAI key) enters the generic route.
        headers: HeaderMap::new(),
        client,
        proxy_url: None,
        proxy_route: None,
        chatgpt: false,
        chatgpt_plan: false,
        wire_api: super::native_contract::WireApi::Responses,
        compact_endpoint: None,
        websocket_endpoint: None,
        default_service_tier: None,
        permit: None,
    })
}
