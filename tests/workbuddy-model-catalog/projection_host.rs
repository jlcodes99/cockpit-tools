//! Real per-read projection with minimal synthetic collection DTOs.
use crate::models::codex::CodexAccount;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Gateway {
    base_url: String,
    upstream_models: Vec<String>,
    upstream_model: String,
    model_capabilities: HashMap<String, bool>,
    supports_vision: bool,
    vision_routing_model: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    id: String,
    account_ids: Vec<String>,
    provider_gateway: Option<Gateway>,
    workbuddy_delegate: Option<String>,
    model_routing: Option<String>,
    allowed_models: Vec<String>,
    excluded_models: Vec<String>,
    secret: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct CodexLocalAccessCollection {
    api_keys: Vec<Key>,
    port: u16,
}
include!(concat!(env!("OUT_DIR"), "/gateway_key_id.rs"));
mod native_workbuddy {
    use super::*;
    include!(concat!(env!("OUT_DIR"), "/native_projection.rs"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collection(account: &CodexAccount) -> CodexLocalAccessCollection {
        CodexLocalAccessCollection {
            port: 12345,
            api_keys: vec![Key {
                id: provider_gateway_api_key_id(&account.id),
                account_ids: vec![account.id.clone()],
                provider_gateway: Some(Gateway {
                    base_url: crate::codex_account::WORKBUDDY_ACP_BASE_URL.into(),
                    upstream_models: vec!["workbuddy-default".into()],
                    upstream_model: "workbuddy-default".into(),
                    model_capabilities: HashMap::new(),
                    supports_vision: false,
                    vision_routing_model: None,
                }),
                workbuddy_delegate: None,
                model_routing: None,
                allowed_models: vec!["chosen".into()],
                excluded_models: vec!["blocked".into()],
                secret: "synthetic-local-key".into(),
            }],
        }
    }

    #[test]
    fn real_projection_refreshes_placeholder_then_real_snapshot_without_mutating_grants() {
        let (mut account, _) = crate::catalog_host::fixture();
        let original = collection(&account);
        let mut projected = original.clone();
        account.api_model_catalog =
            vec!["chosen".into(), "second".into(), "workbuddy-default".into()];
        native_workbuddy::project_managed_catalogs(&mut projected, &[account.clone()]);
        assert_eq!(
            projected.api_keys[0]
                .provider_gateway
                .as_ref()
                .unwrap()
                .upstream_models,
            account.api_model_catalog
        );
        account.api_model_catalog = vec![
            "chosen".into(),
            "replacement".into(),
            "workbuddy-default".into(),
        ];
        native_workbuddy::project_managed_catalogs(&mut projected, &[account.clone()]);
        assert_eq!(
            projected.api_keys[0]
                .provider_gateway
                .as_ref()
                .unwrap()
                .upstream_models,
            account.api_model_catalog
        );
        assert_eq!(
            projected.api_keys[0].allowed_models,
            original.api_keys[0].allowed_models
        );
        assert_eq!(
            projected.api_keys[0].excluded_models,
            original.api_keys[0].excluded_models
        );
        assert_eq!(projected.api_keys[0].secret, original.api_keys[0].secret);
        assert_eq!(projected.port, original.port);
        assert_eq!(
            original.api_keys[0]
                .provider_gateway
                .as_ref()
                .unwrap()
                .upstream_models,
            ["workbuddy-default"]
        );
        account.api_model_catalog.clear();
        native_workbuddy::project_managed_catalogs(&mut projected, &[account]);
        assert!(projected.api_keys[0]
            .provider_gateway
            .as_ref()
            .unwrap()
            .upstream_models
            .is_empty());
        assert!(projected.api_keys[0]
            .provider_gateway
            .as_ref()
            .unwrap()
            .upstream_model
            .is_empty());
    }

    #[test]
    fn real_projection_keeps_mixed_dedicated_unmanaged_and_mismatched_bindings_unchanged() {
        let (mut account, _) = crate::catalog_host::fixture();
        account.api_model_catalog = vec!["chosen".into()];
        for case in 0..6 {
            let mut collection = collection(&account);
            let key = &mut collection.api_keys[0];
            match case {
                0 => key.id = "user-maintained".into(),
                1 => key.model_routing = Some("explicit subset".into()),
                2 => key.workbuddy_delegate = Some("dedicated model and effort".into()),
                3 => key.account_ids.push("other-account".into()),
                4 => {
                    key.provider_gateway.as_mut().unwrap().base_url =
                        "https://unrelated.invalid".into()
                }
                _ => {}
            }
            let mut routed = account.clone();
            if case == 5 {
                routed.api_credential_kind = Some("another-provider".into());
            }
            let original = collection.clone();
            native_workbuddy::project_managed_catalogs(&mut collection, &[routed]);
            assert_eq!(collection, original, "case={case}");
        }
    }
}
