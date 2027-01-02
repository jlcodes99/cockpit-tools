//! Keep catalog credentials in Rust. Only the selected IDs cross the webview boundary.
use crate::modules::{codex_proxy_catalog as catalog, codex_proxy_engine_preflight, codex_proxy_runtime};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub enum ImportProxy {
    Link(String),
    Catalog {
        source_id: String,
        item_id: String,
        group_id: Option<String>,
        selections: BTreeMap<String, String>,
    },
}

pub(crate) struct SelectedProxy {
    binding: Option<String>,
    // A concurrent removal must not lose track of a new catalog binding.
    _source: Option<catalog::SourceGuard>,
}

impl SelectedProxy {
    pub(crate) fn binding(&self) -> Option<&str> {
        self.binding.as_deref()
    }

    pub(crate) async fn resolve(choice: Option<ImportProxy>) -> Result<Self, String> {
        let (binding, source) = match choice {
            None => (None, None),
            Some(ImportProxy::Link(input)) => {
                let url = tokio::task::spawn_blocking(move || {
                    codex_proxy_runtime::normalize_binding(input.trim())
                }).await.map_err(|_| "PROXY_INVALID_URL")??;
                (Some(url), None)
            }
            Some(ImportProxy::Catalog { source_id, item_id, group_id, selections }) => {
                codex_proxy_engine_preflight::require().await?;
                let guard = catalog::SourceGuard::new(source_id.clone())?;
                let binding = catalog::snapshot_with_group(source_id, item_id, selections, group_id).await?;
                (Some(binding), Some(guard))
            }
        };
        Ok(Self { binding, _source: source })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn import_proxy_rejects_invalid_selection_without_falling_back() {
        assert!(SelectedProxy::resolve(None).await.unwrap().binding().is_none());
        for input in ["", "localhost", "file:///not-a-proxy"] {
            assert!(SelectedProxy::resolve(Some(ImportProxy::Link(input.to_owned()))).await.is_err());
        }
        let choice: ImportProxy = serde_json::from_value(serde_json::json!({
            "sourceId": "s", "itemId": "i", "groupId": "g", "selections": {"g":"i"}
        })).unwrap();
        assert!(matches!(choice, ImportProxy::Catalog { group_id: Some(g), .. } if g == "g"));
    }
}
