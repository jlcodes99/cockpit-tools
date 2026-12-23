//! Persist references and display labels only. Credentials are resolved for every attempt.
use crate::modules::codex_local_access::CodexModelProviderGatewayChatTestRequest;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTarget {
    pub provider_id: String,
    pub api_key_id: String,
    pub model: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSource {
    #[serde(flatten)]
    pub target: ProviderTarget,
    pub provider_name: String,
    pub api_key_name: String,
    pub base_url: String,
    pub wire_api: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_scheme: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTargetInfo {
    pub provider_id: String,
    pub provider_name: String,
    pub api_key_id: String,
    pub api_key_name: String,
    pub models: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Provider {
    id: String,
    name: String,
    base_url: String,
    wire_api: Option<String>,
    auth_scheme: Option<String>,
    #[serde(default)]
    model_catalog: Vec<String>,
    api_keys: Vec<ApiKey>,
    #[serde(default)]
    deleted_at: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiKey {
    id: String,
    name: String,
    api_key: String,
}

fn resolve(
    providers: &[Provider],
    target: &ProviderTarget,
) -> Result<(ProviderSource, String, Vec<String>), String> {
    if target.provider_id.trim().is_empty()
        || target.api_key_id.trim().is_empty()
        || target.model.trim().is_empty()
        || target.model.len() > 200
    {
        return Err("pelican.error.invalidRequest".into());
    }
    let provider = providers
        .iter()
        .find(|p| p.id == target.provider_id)
        .ok_or("pelican.error.providerUnavailable")?;
    let key = provider
        .api_keys
        .iter()
        .find(|k| k.id == target.api_key_id && !k.api_key.trim().is_empty())
        .ok_or("pelican.error.providerUnavailable")?;
    let url = reqwest::Url::parse(provider.base_url.trim())
        .map_err(|_| "pelican.error.invalidRequest")?;
    // Do not copy embedded credentials or query secrets into history.
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("pelican.error.invalidRequest".into());
    }
    let wire_api = crate::modules::codex_provider_protocol::normalize_model_provider_wire_api(
        provider.wire_api.as_deref(),
        &provider.base_url,
    );
    Ok((
        ProviderSource {
            target: ProviderTarget {
                model: target.model.trim().into(),
                ..target.clone()
            },
            provider_name: provider.name.clone(),
            api_key_name: key.name.clone(),
            base_url: provider.base_url.trim().trim_end_matches('/').into(),
            wire_api,
            auth_scheme: provider.auth_scheme.clone(),
        },
        key.api_key.clone(),
        provider.model_catalog.clone(),
    ))
}

fn target_infos(providers: &[Provider]) -> Vec<ProviderTargetInfo> {
    providers
        .iter()
        .filter(|provider| provider.deleted_at.unwrap_or_default() == 0)
        .flat_map(|provider| {
            let models = provider
                .model_catalog
                .iter()
                .map(|model| model.trim())
                .filter(|model| !model.is_empty())
                .collect::<Vec<_>>();
            let mut unique_models = Vec::new();
            for model in models {
                if !unique_models
                    .iter()
                    .any(|existing: &String| existing.as_str() == model)
                {
                    unique_models.push(model.to_string());
                }
            }
            provider
                .api_keys
                .iter()
                .filter(|key| !key.api_key.trim().is_empty())
                .map(move |key| ProviderTargetInfo {
                    provider_id: provider.id.clone(),
                    provider_name: provider.name.clone(),
                    api_key_id: key.id.clone(),
                    api_key_name: key.name.clone(),
                    models: unique_models.clone(),
                })
        })
        .collect()
}

pub(super) fn list_from_json(raw: &str) -> Result<Vec<ProviderTargetInfo>, String> {
    let providers: Vec<Provider> =
        serde_json::from_str(raw).map_err(|_| "pelican.error.providerUnavailable".to_string())?;
    Ok(target_infos(&providers))
}

pub async fn list_targets() -> Result<Vec<ProviderTargetInfo>, String> {
    tokio::time::timeout(super::IO_TIMEOUT, async move {
        tokio::task::spawn_blocking(move || {
            let path = crate::modules::account::get_data_dir()?.join("codex_model_providers.json");
            if !path.exists() {
                return Ok(Vec::new());
            }
            if std::fs::metadata(&path)
                .map_err(|_| "pelican.error.providerUnavailable")?
                .len()
                > 16 * 1024 * 1024
            {
                return Err("pelican.error.providerUnavailable".into());
            }
            let raw =
                std::fs::read_to_string(&path).map_err(|_| "pelican.error.providerUnavailable")?;
            list_from_json(&raw)
        })
        .await
        .map_err(|_| "pelican.error.providerUnavailable".to_string())?
    })
    .await
    .map_err(|_| "pelican.error.storageTimeout".to_string())?
}

async fn read_targets(
    targets: Vec<ProviderTarget>,
) -> Result<Vec<(ProviderSource, String, Vec<String>)>, String> {
    static SLOTS: std::sync::LazyLock<std::sync::Arc<tokio::sync::Semaphore>> =
        std::sync::LazyLock::new(|| std::sync::Arc::new(tokio::sync::Semaphore::new(4)));
    tokio::time::timeout(super::IO_TIMEOUT, async move {
        let permit = SLOTS
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| "pelican.error.providerUnavailable".to_string())?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let path = crate::modules::account::get_data_dir()?.join("codex_model_providers.json");
            // Bound a corrupt or unexpectedly large catalog before allocating it.
            if std::fs::metadata(&path)
                .map_err(|_| "pelican.error.providerUnavailable")?
                .len()
                > 16 * 1024 * 1024
            {
                return Err("pelican.error.providerUnavailable".into());
            }
            let raw =
                std::fs::read_to_string(path).map_err(|_| "pelican.error.providerUnavailable")?;
            let providers: Vec<Provider> = serde_json::from_str(&raw)
                .map_err(|_| "pelican.error.providerUnavailable".to_string())?;
            targets
                .iter()
                .map(|target| resolve(&providers, target))
                .collect()
        })
        .await
        .map_err(|_| "pelican.error.providerUnavailable".to_string())?
    })
    .await
    .map_err(|_| "pelican.error.storageTimeout".to_string())?
}

pub(super) async fn sources(targets: Vec<ProviderTarget>) -> Result<Vec<ProviderSource>, String> {
    Ok(read_targets(targets)
        .await?
        .into_iter()
        .map(|(source, _, _)| source)
        .collect())
}

pub(super) async fn request(
    source: &ProviderSource,
    run_id: &str,
    prompt: &str,
) -> Result<CodexModelProviderGatewayChatTestRequest, String> {
    let (current, api_key, model_catalog) = read_targets(vec![source.target.clone()])
        .await?
        .pop()
        .ok_or("pelican.error.providerUnavailable")?;
    // Never send historical continuation to a newly configured endpoint or protocol.
    if current.base_url != source.base_url || current.wire_api != source.wire_api {
        return Err("pelican.error.providerChanged".into());
    }
    Ok(CodexModelProviderGatewayChatTestRequest {
        auth_scheme: current.auth_scheme.clone(),
        run_id: run_id.into(),
        provider_id: source.target.provider_id.clone(),
        provider_name: source.provider_name.clone(),
        base_url: current.base_url,
        api_key_id: Some(source.target.api_key_id.clone()),
        api_key_name: Some(source.api_key_name.clone()),
        api_key,
        wire_api: current.wire_api,
        model_catalog,
        model_id: source.target.model.clone(),
        prompt: prompt.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_available_targets_without_provider_secrets() {
        let providers = list_from_json(
            r#"[
                {
                    "id": "provider-1",
                    "name": "Relay",
                    "baseUrl": "https://relay.example/v1",
                    "wireApi": "responses",
                    "modelCatalog": ["model-1", " model-1 ", "model-2", ""],
                    "apiKeys": [
                        {"id": "key-1", "name": "Key 1", "apiKey": "sk-secret"},
                        {"id": "key-empty", "name": "Empty", "apiKey": " "}
                    ]
                },
                {
                    "id": "provider-deleted",
                    "name": "Old",
                    "baseUrl": "https://old.example/v1",
                    "modelCatalog": ["old-model"],
                    "apiKeys": [{"id": "old-key", "name": "Old", "apiKey": "sk-old"}],
                    "deletedAt": 123
                }
            ]"#,
        )
        .unwrap();
        assert_eq!(providers.len(), 1);
        assert_eq!(providers[0].provider_id, "provider-1");
        assert_eq!(providers[0].api_key_id, "key-1");
        assert_eq!(providers[0].models, ["model-1", "model-2"]);
        let serialized = serde_json::to_string(&providers).unwrap();
        assert!(!serialized.contains("sk-secret"));
        assert!(!serialized.contains("key-empty"));
        assert!(!serialized.contains("provider-deleted"));
    }

    #[test]
    fn rejects_a_corrupt_provider_file() {
        assert_eq!(
            list_from_json("{").unwrap_err(),
            "pelican.error.providerUnavailable"
        );
    }
}
