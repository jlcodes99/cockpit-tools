//! Native ZCode API-key and OAuth provider credentials.
//! Sources are read from the encrypted ZCode account store only at request time.

use crate::models::{codex::CodexAccount, zcode::ZcodeAccount};
use axum::http::{HeaderMap, HeaderValue};

use crate::modules::zcode_account::ZCODE_PLAN_API_BASE_URL;

pub(super) fn credential_headers(source: &ZcodeAccount) -> Result<HeaderMap, String> {
    let api_key = source
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "ZCode API Key is empty".to_string())?;
    let mut headers = HeaderMap::new();
    let mut value = HeaderValue::from_str(api_key).map_err(|_| "Invalid ZCode API key")?;
    value.set_sensitive(true);
    headers.insert("x-api-key", value);
    Ok(headers)
}

pub(super) fn oauth_credential_headers(source: &ZcodeAccount) -> Result<HeaderMap, String> {
    oauth_credential_headers_with_client_headers(
        source,
        crate::modules::zcode_account::zcode_client_headers,
    )
}

fn oauth_credential_headers_with_client_headers(
    source: &ZcodeAccount,
    client_headers: impl FnOnce() -> HeaderMap,
) -> Result<HeaderMap, String> {
    let session_token = crate::modules::zcode_account::oauth_inference_session(source)?;
    let mut headers = client_headers();
    let mut authorization = HeaderValue::from_str(&format!("Bearer {session_token}"))
        .map_err(|_| "Invalid ZCode OAuth token")?;
    authorization.set_sensitive(true);
    headers.insert("authorization", authorization);
    Ok(headers)
}

pub(super) fn base_url(source: &ZcodeAccount) -> &'static str {
    if source.auth_mode == crate::models::zcode::ZcodeAuthMode::Oauth {
        // bigmodel OAuth 已在凭据构造处 fail closed；这里只承接 Z.ai 个人 Start Plan。
        ZCODE_PLAN_API_BASE_URL
    } else if source.provider.eq_ignore_ascii_case("bigmodel") {
        crate::modules::zcode_account::BIGMODEL_API_BASE_URL
    } else {
        crate::modules::zcode_account::ZAI_API_BASE_URL
    }
}

pub(super) fn bind_owner(account: &mut CodexAccount, source: &ZcodeAccount) {
    account.user_id = source.user_id.clone();
    account.account_id = Some(source.id.clone());
    account.openai_api_key = None;
}
