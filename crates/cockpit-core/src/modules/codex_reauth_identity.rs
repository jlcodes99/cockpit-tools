//! Same-address logins may represent different Codex workspaces. Validate the
//! original record before the OAuth writer touches credentials or its index.
use super::{
    decode_jwt_payload, extract_chatgpt_account_id_from_access_token,
    extract_chatgpt_organization_id_from_access_token, normalize_optional_ref, CodexAccount,
};

pub(super) const MISMATCH: &str = "CODEX_OAUTH_RESTART_REQUIRED: CODEX_OAUTH_WORKSPACE_MISMATCH";

pub(super) fn verify(
    saved: &CodexAccount,
    user: Option<&str>,
    workspace: Option<&str>,
    organization: Option<&str>,
    merging_records: bool,
) -> Result<(), String> {
    // Prefer the same token claims the writer uses, falling back per field
    // for older records with incomplete or no longer readable ID tokens.
    let auth = decode_jwt_payload(&saved.tokens.id_token)
        .ok()
        .and_then(|p| p.auth_data);
    let old_user = auth
        .as_ref()
        .and_then(|a| normalize_optional_ref(a.chatgpt_user_id.as_deref()))
        .or_else(|| normalize_optional_ref(saved.user_id.as_deref()));
    let old_workspace = extract_chatgpt_account_id_from_access_token(&saved.tokens.access_token)
        .or_else(|| {
            auth.as_ref()
                .and_then(|a| normalize_optional_ref(a.account_id.as_deref()))
        })
        .or_else(|| normalize_optional_ref(saved.account_id.as_deref()));
    let old_org = extract_chatgpt_organization_id_from_access_token(&saved.tokens.access_token)
        .or_else(|| {
            auth.as_ref()
                .and_then(|a| normalize_optional_ref(a.organization_id.as_deref()))
        })
        .or_else(|| normalize_optional_ref(saved.organization_id.as_deref()));
    let conflict = |old: &Option<String>, new: Option<&str>| {
        old.as_deref()
            .zip(normalize_optional_ref(new).as_deref())
            .is_some_and(|(a, b)| a != b)
    };
    // Missing historical fields alone do not block an in-place refresh.
    // Removing a second record does require proof of the same workspace.
    if conflict(&old_user, user)
        || conflict(&old_workspace, workspace)
        || conflict(&old_org, organization)
        || (merging_records
            && (old_workspace.is_none() || normalize_optional_ref(workspace).is_none()))
    {
        return Err(MISMATCH.into());
    }
    Ok(())
}
