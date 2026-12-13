// Dedicated WorkBuddy grants are immutable and revocation is monotonic. This
// merge runs both inside the disk field transaction and on runtime publication,
// so an unrelated stale settings/usage snapshot cannot resurrect a deleted key.
fn merge_workbuddy_delegate_revocations(
    next: &mut CodexLocalAccessCollection,
    previous_keys: &[CodexLocalAccessApiKey],
    previous_revoked: &[String],
) {
    let mut revoked: std::collections::BTreeSet<String> = next
        .workbuddy_delegate_revoked_key_ids
        .iter()
        .chain(previous_revoked)
        .cloned()
        .collect();
    for previous in previous_keys
        .iter()
        .filter(|key| key.workbuddy_delegate.is_some())
    {
        match next.api_keys.iter_mut().find(|key| key.id == previous.id) {
            Some(key) => {
                // An existing dedicated key cannot be repurposed by a generic
                // editor that omitted its typed execution mode.
                key.workbuddy_delegate = previous.workbuddy_delegate.clone();
                // A stale snapshot must keep the model catalog and its allowlist together.
                if let Some(catalog) = &previous.acp_desktop_catalog {
                    if key.acp_desktop_catalog.as_ref().is_none_or(|next| next.revision <= catalog.revision) {
                        key.acp_desktop_catalog = Some(catalog.clone());
                        key.allowed_models = previous.allowed_models.clone();
                    }
                }
                if !previous.enabled || !key.enabled {
                    revoked.insert(key.id.clone());
                }
            }
            None => {
                revoked.insert(previous.id.clone());
            }
        }
    }
    for key in &next.api_keys {
        if key.workbuddy_delegate.is_some() && !key.enabled {
            revoked.insert(key.id.clone());
        }
    }
    for key in &mut next.api_keys {
        if revoked.contains(&key.id) {
            key.enabled = false;
        }
    }
    next.workbuddy_delegate_revoked_key_ids = revoked.into_iter().collect();
}
