use serde_json::{json, Map, Value};

fn is_oauth(auth: &Map<String, Value>) -> bool {
    // Older Codex records and the CLI writer omit auth_mode.
    auth.get("auth_mode").is_none_or(|mode| mode == "chatgpt")
        && auth.get("authMode").is_none_or(|mode| mode == "chatgpt")
        && auth.get("type").is_none_or(|kind| kind == "codex")
        && [
            "OPENAI_API_KEY",
            "openai_api_key",
            "credentials",
            "personal_access_token",
            "agent_identity",
            "agentIdentity",
        ]
        .iter()
        .all(|key| auth.get(*key).is_none_or(Value::is_null))
}

fn nonempty(value: &Value) -> bool {
    value.as_str().is_some_and(|s| !s.trim().is_empty())
}

/// These fields identify one login. A matching email or workspace alone is
/// insufficient, especially after reauthorization or a token rotation.
pub(super) fn preserve_unchanged_login_metadata(previous: &Map<String, Value>, next: &mut Value) {
    if !is_oauth(previous) || !next.as_object().is_some_and(is_oauth) {
        return;
    }
    let (Some(old), Some(new)) = (
        previous.get("tokens").and_then(Value::as_object),
        next.get_mut("tokens").and_then(Value::as_object_mut),
    ) else {
        return;
    };
    if new.contains_key("login_owner_id")
        || new.contains_key("oauth_provenance")
        || old.get("account_id") != new.get("account_id")
        || old.get("account_id").is_some_and(|id| !nonempty(id))
        || ["id_token", "access_token", "refresh_token"]
            .iter()
            .any(|key| !old.get(*key).is_some_and(nonempty) || old.get(*key) != new.get(*key))
    {
        return;
    }

    if let Some(owner) = old.get("login_owner_id").filter(|id| nonempty(id)) {
        new.insert("login_owner_id".into(), owner.clone());
    }
    if let Some(source) = old.get("oauth_provenance") {
        if nonempty(&source["issuer"]) && nonempty(&source["client_id"]) {
            new.insert(
                "oauth_provenance".into(),
                json!({"issuer": source["issuer"], "client_id": source["client_id"]}),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login() -> Value {
        json!({"auth_mode": "chatgpt", "tokens": {
            "id_token": "id", "access_token": "access", "refresh_token": "refresh",
            "account_id": "workspace"
        }})
    }

    fn previous() -> Map<String, Value> {
        let mut old = login();
        old["tokens"]["login_owner_id"] = json!("owner");
        old["tokens"]["oauth_provenance"] =
            json!({"issuer": "https://example.org", "client_id": "cli"});
        old.as_object().unwrap().clone()
    }

    #[test]
    fn keep_only_known_fields_for_the_same_login_including_legacy_mode() {
        let mut old = previous();
        old["tokens"]["unknown"] = json!(true);
        let mut next = login();
        next.as_object_mut().unwrap().remove("auth_mode");
        next["type"] = json!("codex");
        preserve_unchanged_login_metadata(&old, &mut next);
        assert_eq!(next["tokens"]["login_owner_id"], "owner");
        assert_eq!(
            next["tokens"]["oauth_provenance"],
            old["tokens"]["oauth_provenance"]
        );
        assert!(next["tokens"].get("unknown").is_none());
    }

    #[test]
    fn never_transfer_metadata_to_a_replacement_login_or_another_auth_mode() {
        let old = previous();
        for key in ["account_id", "access_token", "refresh_token", "id_token"] {
            let mut next = login();
            next["tokens"][key] = json!("replacement");
            let expected = next.clone();
            preserve_unchanged_login_metadata(&old, &mut next);
            assert_eq!(next, expected);
        }
        for key in [
            "auth_mode",
            "authMode",
            "OPENAI_API_KEY",
            "personal_access_token",
            "agent_identity",
        ] {
            let mut mixed = old.clone();
            mixed.insert(key.into(), json!("other"));
            let mut next = login();
            preserve_unchanged_login_metadata(&mixed, &mut next);
            assert_eq!(next, login());
        }
    }

    #[test]
    fn optional_fields_are_independent_and_invalid_shapes_are_ignored() {
        let mut old = previous();
        old["tokens"]["oauth_provenance"]["client_id"] = json!(false);
        let mut next = login();
        preserve_unchanged_login_metadata(&old, &mut next);
        assert_eq!(next["tokens"]["login_owner_id"], "owner");
        assert!(next["tokens"].get("oauth_provenance").is_none());

        let mut old = previous();
        old["tokens"]["login_owner_id"] = json!(" ");
        let mut next = login();
        preserve_unchanged_login_metadata(&old, &mut next);
        assert!(next["tokens"].get("login_owner_id").is_none());
        assert_eq!(
            next["tokens"]["oauth_provenance"],
            old["tokens"]["oauth_provenance"]
        );
    }

    #[test]
    fn skip_incomplete_credentials_and_respect_explicit_metadata() {
        let mut old = previous();
        let mut next = login();
        old["tokens"]["refresh_token"] = json!("");
        next["tokens"]["refresh_token"] = json!("");
        let expected = next.clone();
        preserve_unchanged_login_metadata(&old, &mut next);
        assert_eq!(next, expected);

        let mut next = login();
        next["tokens"]["login_owner_id"] = json!("explicit");
        let expected = next.clone();
        preserve_unchanged_login_metadata(&previous(), &mut next);
        assert_eq!(next, expected);
    }
}
