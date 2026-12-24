const ANTIGRAVITY_API_KEY_ID_PREFIX: &str = "antigravity-api-service:";

fn is_antigravity_api_key_id(id: &str) -> bool {
    id.starts_with(ANTIGRAVITY_API_KEY_ID_PREFIX)
}

fn is_antigravity_api_model(model: &str) -> bool {
    model
        .strip_prefix(ANTIGRAVITY_ACP_PREFIX)
        .is_some_and(antigravity_acp_model_id)
}

fn antigravity_api_key_path() -> Result<PathBuf, String> {
    Ok(account::get_data_dir()?.join("antigravity_api_service_key.json"))
}

#[derive(Clone, Serialize, Deserialize)]
struct AntigravityApiSecret {
    id: String,
    key: String,
}

impl AntigravityApiSecret {
    fn new() -> Self {
        Self {
            id: format!(
                "{ANTIGRAVITY_API_KEY_ID_PREFIX}{}",
                generate_local_api_key_id()
            ),
            key: generate_local_api_key(),
        }
    }

    fn as_gateway_key(&self) -> CodexLocalAccessApiKey {
        let mut key = build_local_access_api_key(Some("Antigravity API Service"));
        key.id.clone_from(&self.id);
        key.key.clone_from(&self.key);
        key
    }
}

// The dedicated credential is never a configured Codex key: no export, primary
// key selection, sidecar or per-profile listener can inherit this authorization.
// A fresh caller ID on creation also invalidates connections using a revoked key.
static ANTIGRAVITY_API_SECRET: TokioMutex<Option<Option<AntigravityApiSecret>>> =
    TokioMutex::const_new(None);

fn read_antigravity_api_secret(path: &Path) -> Result<Option<AntigravityApiSecret>, String> {
    match std::fs::read_to_string(path) {
        Ok(raw) => {
            let secret: Option<AntigravityApiSecret> =
                serde_json::from_str(&raw).map_err(|err| err.to_string())?;
            if secret.as_ref().is_some_and(|secret| {
                !is_antigravity_api_key_id(&secret.id) || secret.key.trim().is_empty()
            }) {
                return Err("Invalid Antigravity API key configuration".into());
            }
            Ok(secret)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

async fn load_antigravity_api_secret(
    cached: &mut Option<Option<AntigravityApiSecret>>,
) -> Result<(), String> {
    if cached.is_none() {
        let path = antigravity_api_key_path()?;
        *cached = Some(
            tokio::task::spawn_blocking(move || read_antigravity_api_secret(&path))
                .await
                .map_err(|err| err.to_string())??,
        );
    }
    Ok(())
}

fn antigravity_api_gateway_eligible(collection: &CodexLocalAccessCollection) -> bool {
    collection.enabled
        && collection.gateway_mode == CodexLocalAccessGatewayMode::Native
        && collection.access_scope == CodexLocalAccessScope::Localhost
}

async fn antigravity_api_gateway_key(
    collection: &CodexLocalAccessCollection,
) -> Option<CodexLocalAccessApiKey> {
    if !antigravity_api_gateway_eligible(collection) {
        return None;
    }
    let mut cached = ANTIGRAVITY_API_SECRET.lock().await;
    load_antigravity_api_secret(&mut cached).await.ok()?;
    cached
        .as_ref()
        .and_then(Option::as_ref)
        .map(AntigravityApiSecret::as_gateway_key)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AntigravityApiKeyAction {
    Status,
    Create,
    Revoke,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AntigravityApiServiceState {
    configured: bool,
    requires_localhost: bool,
    base_url: Option<String>,
    api_key: Option<String>,
    model_ids: Vec<String>,
}

pub(crate) async fn antigravity_api_service(
    action: AntigravityApiKeyAction,
) -> Result<AntigravityApiServiceState, String> {
    ensure_runtime_loaded_without_start().await?;
    let (collection, port) = {
        let runtime = gateway_runtime().lock().await;
        let port = runtime
            .collection
            .as_ref()
            .filter(|collection| antigravity_api_gateway_eligible(collection))
            .filter(|_| {
                runtime.running
                    && runtime.native_handle.is_some()
                    && runtime.actual_bind_host.as_deref()
                        == Some(CODEX_LOCAL_ACCESS_LOCALHOST_BIND_HOST)
            })
            .and(runtime.actual_port);
        (runtime.collection.clone(), port)
    };

    let mut cached = ANTIGRAVITY_API_SECRET.lock().await;
    // Allow revocation even if the gateway is stopped or a saved credential is damaged.
    if !matches!(action, AntigravityApiKeyAction::Revoke) {
        load_antigravity_api_secret(&mut cached).await?;
    }
    let existing = cached.as_ref().and_then(Option::as_ref);
    let change = match action {
        AntigravityApiKeyAction::Status => None,
        AntigravityApiKeyAction::Create if port.is_none() => {
            return Err("Start the shared native API service in localhost mode first".into());
        }
        AntigravityApiKeyAction::Create if existing.is_none() => {
            Some(Some(AntigravityApiSecret::new()))
        }
        AntigravityApiKeyAction::Create => None,
        AntigravityApiKeyAction::Revoke => Some(None),
    };
    if let Some(next) = change {
        let path = antigravity_api_key_path()?;
        let raw = serde_json::to_string(&next).map_err(|err| err.to_string())?;
        tokio::task::spawn_blocking(move || {
            crate::modules::atomic_write::write_secret_string_atomic(&path, &raw)
        })
        .await
        .map_err(|err| err.to_string())??;
        *cached = Some(next);
    }

    let key = cached.as_ref().and_then(Option::as_ref);
    let model_ids = collection
        .as_ref()
        .filter(|_| port.is_some())
        .map(|collection| {
            let mut models: Vec<_> = acp_pool_models(collection, None)
                .into_iter()
                .filter_map(|(slug, member, _)| {
                    member
                        .starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX)
                        .then_some(slug)
                })
                .collect();
            models.sort();
            models.dedup();
            models
        })
        .unwrap_or_default();
    Ok(AntigravityApiServiceState {
        configured: key.is_some(),
        requires_localhost: collection
            .as_ref()
            .is_some_and(|collection| collection.access_scope != CodexLocalAccessScope::Localhost),
        base_url: port.map(|port| {
            build_base_url_with_host(port, CodexLocalAccessClientBaseUrlHost::Ipv4Loopback)
        }),
        api_key: port.and(key).map(|key| key.key.clone()),
        model_ids,
    })
}

#[cfg(test)]
// The existing PR build matrix runs the `acp_instance_tests` filter.
mod antigravity_service_acp_instance_tests {
    use super::*;
    use native_contract::Host;

    fn fixture() -> CodexLocalAccessCollection {
        serde_json::from_value(json!({
            "enabled": true, "port": 1455, "apiKey": "codex-fixture",
            "accountIds": [], "createdAt": 1, "updatedAt": 1,
            "gatewayMode": "native", "accessScope": "localhost",
        }))
        .unwrap()
    }

    #[test]
    fn antigravity_service_scope_rejects_missing_foreign_and_remapped_models() {
        let mut pool = fixture();
        let ordinary = build_local_access_api_key(None);
        let mut scoped = build_local_access_api_key(Some("Antigravity API Service"));
        scoped.id = "antigravity-api-service:fixture".into();

        assert!(native_model_for_key(&pool, Some(&ordinary), "gpt-6.2-astra").is_ok());
        assert!(native_model_for_key(&pool, Some(&scoped), "antigravity/alpha").is_ok());
        for model in [
            "",
            "gpt-6.2-astra",
            "workbuddy/alpha",
            "team/antigravity/alpha",
        ] {
            assert!(
                native_model_for_key(&pool, Some(&scoped), model).is_err(),
                "{model}"
            );
        }
        pool.model_aliases = serde_json::from_value(json!([
            {"alias": "antigravity/alpha", "sourceModel": "gpt-6.2-astra"}
        ]))
        .unwrap();
        assert!(native_model_for_key(&pool, Some(&scoped), "antigravity/alpha").is_err());
    }

    #[tokio::test]
    async fn antigravity_service_catalog_and_caller_are_independent_of_codex() {
        let mut pool = fixture();
        pool.enabled = true;
        pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
        pool.access_scope = CodexLocalAccessScope::Localhost;
        let ordinary = build_local_access_api_key(Some("Codex fixture"));
        let secret = AntigravityApiSecret::new();
        let ag = "antigravity-oauth:fixture".to_owned();
        let wb = "workbuddy-oauth:fixture".to_owned();
        pool.account_ids = vec![ag.clone(), wb.clone()];
        pool.antigravity_account_models.insert(
            ag,
            acp_instance_tests::fixture(AcpLaunchPlatform::Antigravity).acp_models,
        );
        pool.workbuddy_account_models.insert(
            wb,
            acp_instance_tests::fixture(AcpLaunchPlatform::Workbuddy).acp_models,
        );
        // The scope follows the provider source as well as the displayed model name.
        // A stale or malformed non-Antigravity member must not enter the scoped catalog.
        let foreign = "other-provider:fixture".to_owned();
        pool.account_ids.push(foreign.clone());
        let mut foreign_models = acp_instance_tests::fixture(AcpLaunchPlatform::Antigravity).acp_models;
        foreign_models[0].id = "foreign".into();
        foreign_models.truncate(1);
        pool.antigravity_account_models.insert(foreign, foreign_models);
        pool.api_keys = vec![ordinary.clone(), secret.as_gateway_key()];

        let host = NativeHostBridge::for_collection(pool.clone());
        let caller = host.authorize(&secret.key).await.unwrap();
        let catalog = host.models(&caller).await.unwrap();
        assert_eq!(catalog["data"].as_array().unwrap().len(), 2);
        for (list, field) in [("models", "slug"), ("data", "id")] {
            let entries = catalog[list].as_array().unwrap();
            assert_eq!(entries[0][field], "antigravity/alpha");
            assert_eq!(entries[1][field], "antigravity/beta");
        }

        for model in [
            "",
            "gpt-6.2-astra",
            "workbuddy/alpha",
            "antigravity/unlisted",
        ] {
            assert!(host
                .workbuddy_delegate_route(&caller, model, None, false, None, &[])
                .await
                .is_err());
        }
        assert!(host.authorize_management(&secret.key).await.is_err());
        let image_request = native_contract::ImageRouteRequest {
            model: Some("gpt-image-2".into()), responses_model: None, edit: false,
            target_account_id: None, force_refresh: false, preferred_account_id: None,
            excluded_account_ids: vec![],
        };
        let Err(error) = host.image_route(&caller, image_request).await else {
            panic!("scoped key must not have image generation access");
        };
        assert_eq!(error.status, 403);
        assert_eq!(error.code, "image_generation_disabled");
        let before = host.authorize(&ordinary.key).await.unwrap();
        assert_eq!(before.id, ordinary.id);

        pool.api_keys.retain(|key| key.id != secret.id);
        let revoked = NativeHostBridge::for_collection(pool);
        assert!(revoked.authorize(&secret.key).await.is_err());
        assert!(revoked.models(&caller).await.is_err());
        let after = revoked.authorize(&ordinary.key).await.unwrap();
        assert_eq!(before.id, after.id);
    }

    #[test]
    fn antigravity_service_requires_the_native_loopback_gateway() {
        let mut pool = fixture();
        pool.enabled = true;
        pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
        pool.access_scope = CodexLocalAccessScope::Localhost;
        assert!(antigravity_api_gateway_eligible(&pool));
        pool.access_scope = CodexLocalAccessScope::Lan;
        assert!(!antigravity_api_gateway_eligible(&pool));
        pool.access_scope = CodexLocalAccessScope::Localhost;
        pool.enabled = false;
        assert!(!antigravity_api_gateway_eligible(&pool));
    }

    #[test]
    fn antigravity_service_can_persist_and_revoke_its_own_secret() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("antigravity-key.json");
        assert!(read_antigravity_api_secret(&path).unwrap().is_none());
        let secret = AntigravityApiSecret::new();
        let raw = serde_json::to_string(&Some(&secret)).unwrap();
        crate::modules::atomic_write::write_secret_string_atomic(&path, &raw).unwrap();
        let saved = read_antigravity_api_secret(&path).unwrap().unwrap();
        assert!(native_key_matches(&saved.key, &secret.key));
        assert_eq!(saved.id, secret.id);
        crate::modules::atomic_write::write_secret_string_atomic(&path, "null").unwrap();
        assert!(read_antigravity_api_secret(&path).unwrap().is_none());
        assert_ne!(secret.id, AntigravityApiSecret::new().id);
    }
}
