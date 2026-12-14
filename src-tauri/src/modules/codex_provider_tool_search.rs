//! Model-scoped client tool search advertised by a provider's existing /models request.
//! No inference probe. A catalog for one key or protocol cannot grant support to another.
use crate::models::codex::CodexAccount;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

type Models = HashMap<String, bool>;
static CACHE: LazyLock<Mutex<HashMap<String, Discovery>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn scope(base: &str, key: &str, protocol: &str) -> String {
    let mut hash = Sha256::new();
    for part in [base.trim().trim_end_matches('/'), key.trim(), protocol] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    format!("{:x}", hash.finalize())
}

fn cache_file(root: &Path, id: &str) -> PathBuf {
    root.join("codex-provider-model-discovery")
        .join(format!("{id}.search.json"))
}

pub(crate) struct Discovery {
    order: u64,
    models: Models,
}

impl Default for Discovery {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            order: NEXT.fetch_add(1, Ordering::Relaxed),
            models: Models::new(),
        }
    }
}

impl Discovery {
    pub(crate) fn add_page(&mut self, page: &Value) {
        // Some providers return both the OpenAI ID list and Codex metadata.
        for (list, field) in [("data", "id"), ("models", "slug")] {
            for entry in page[list].as_array().into_iter().flatten() {
                let Some(id) = entry[field]
                    .as_str()
                    .or_else(|| entry["id"].as_str())
                    .map(str::trim)
                    .filter(|id| !id.is_empty())
                else {
                    continue;
                };
                let Some(flag) = entry
                    .get("supports_search_tool")
                    .or_else(|| entry.pointer("/model_info/supports_search_tool"))
                    .and_then(Value::as_bool)
                else {
                    continue;
                };
                self.models
                    .entry(id.to_owned())
                    .and_modify(|v| *v &= flag)
                    .or_insert(flag);
            }
        }
    }

    pub(crate) async fn publish(
        mut self,
        base: &str,
        key: &str,
        protocol: &str,
        ids: &[super::codex_provider_discovered_models::CodexModelProviderModel],
    ) {
        if !matches!(protocol, "responses" | "chat_completions") {
            return;
        }
        let allowed: std::collections::HashSet<_> = ids.iter().map(|m| m.id.as_str()).collect();
        self.models.retain(|id, _| allowed.contains(id.as_str()));
        let id = scope(base, key, protocol);
        let result = tokio::task::spawn_blocking(move || {
            #[cfg(not(test))]
            let root = super::config::get_shared_dir();
            #[cfg(test)]
            let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
            #[cfg(test)]
            let root = temp.path().to_owned();
            self.save(&root, id)
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
        if let Err(error) = result {
            super::logger::log_warn(&format!("[Codex] 保存供应商工具搜索能力失败: {error}"));
        }
    }

    fn save(self, root: &Path, id: String) -> Result<(), String> {
        let path = cache_file(root, &id);
        // Manual and launch discovery can overlap. Serialize publication for this
        // source only, without holding the routing cache lock across disk I/O.
        super::atomic_write::with_path_write_lock(&path.with_extension("publish"), || {
            if CACHE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&id)
                .is_some_and(|newer| newer.order > self.order)
            {
                return Ok(());
            }
            let result = if self.models.is_empty() {
                super::atomic_write::remove_file_locked(&path).map(|_| ())
            } else {
                let json = serde_json::to_string(&self.models).map_err(|e| e.to_string())?;
                super::atomic_write::write_secret_string_atomic_if_changed(&path, &json).map(|_| ())
            };
            CACHE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(id, self);
            result
        })
    }
}

fn load(root: &Path, id: String) {
    let read = || -> Result<Models, String> {
        let file = match std::fs::File::open(cache_file(root, &id)) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Models::new()),
            Err(err) => return Err(err.to_string()),
        };
        serde_json::from_reader(std::io::BufReader::new(
            file.take(super::codex_model_catalog::MAX_CATALOG_BYTES as u64),
        ))
        .map_err(|e| e.to_string())
    };
    match read() {
        Ok(map) => {
            CACHE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .entry(id)
                .or_insert(Discovery {
                    order: 0,
                    models: map,
                });
        }
        Err(error) => {
            super::logger::log_warn(&format!("[Codex] 读取供应商工具搜索能力失败: {error}"))
        }
    }
}

// Called from the same blocking workers that load provider accounts and catalogs.
pub(crate) fn warm(account: &CodexAccount) {
    if !account.is_api_key_auth() {
        return;
    }
    let (Some(base), Some(key)) = (
        account.api_base_url.as_deref(),
        account.openai_api_key.as_deref(),
    ) else {
        return;
    };
    let protocol = account.api_wire_api.as_deref().unwrap_or("responses");
    if matches!(protocol, "responses" | "chat_completions") {
        let id = scope(base, key, protocol);
        if !CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&id)
        {
            load(&super::config::get_shared_dir(), id);
        }
    }
}

pub(crate) fn supported(base: &str, key: &str, protocol: &str, upstream: &str) -> bool {
    let id = scope(base, key, protocol);
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&id)
        .and_then(|entry| entry.models.get(upstream.trim()))
        .copied()
        == Some(true)
}

#[cfg(test)]
pub(crate) fn fixture(base: &str, key: &str, protocol: &str, page: Value) {
    let mut discovery = Discovery::default();
    discovery.add_page(&page);
    CACHE
        .lock()
        .unwrap()
        .insert(scope(base, key, protocol), discovery);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn provider_search_uses_only_explicit_per_model_metadata_and_scoped_cache() {
        let tmp = tempfile::tempdir().unwrap();
        let base = "https://fixture.invalid/v1/";
        let key = "test-discovery-key";
        let protocol = "responses";
        let id = scope(base, key, protocol);
        let mut result = Discovery::default();
        result.add_page(&json!({"data":[
            {"id":"a","capabilities":["tools"]},
            {"id":"b","supports_search_tool":"true"},
            {"id":"c","model_info":{"supports_search_tool":true}},
            {"id":"d","supports_search_tool":true}],
            "models":[{"slug":"a","supports_search_tool":true}]}));
        result.add_page(&json!({"models":[{"slug":"d","supports_search_tool":false}]}));
        result.save(tmp.path(), id.clone()).unwrap();
        let path = cache_file(tmp.path(), &id);
        assert!(!std::fs::read_to_string(&path).unwrap().contains(key));
        CACHE.lock().unwrap().remove(&id);
        load(tmp.path(), id.clone());
        assert!(supported(base, key, protocol, "a"));
        assert!(supported(base, key, protocol, "c"));
        for unknown in ["b", "d", "vendor/a", "A", "e"] {
            assert!(!supported(base, key, protocol, unknown));
        }
        assert!(!supported(base, key, "chat_completions", "a"));
        assert!(!supported(base, "second-key", protocol, "a"));
        assert!(!supported("https://other.invalid", key, protocol, "a"));
        let mut earlier = Discovery::default();
        earlier.add_page(&json!({"models":[{"slug":"a","supports_search_tool":true}]}));
        Discovery::default().save(tmp.path(), id.clone()).unwrap();
        earlier.save(tmp.path(), id).unwrap();
        assert!(!supported(base, key, protocol, "a"));
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn provider_search_discovery_waits_for_all_pages_and_revokes_missing_flags() {
        use crate::modules::codex_provider_discovered_models::fetch_provider_models;
        use axum::{extract::Query, routing::get, Json, Router};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let phase = std::sync::Arc::new(AtomicU64::new(0));
        let state = phase.clone();
        let app = Router::new().route(
            "/v1/models",
            get(move |Query(params): Query<HashMap<String, String>>| {
                let phase = state.load(Ordering::Relaxed);
                async move {
                    if phase == 2 {
                        return Ok(Json(json!({"data":[{"id":"astra"}]})));
                    }
                    if params.get("after_id").is_some_and(|id| id == "astra") {
                        if phase == 1 {
                            return Err(axum::http::StatusCode::BAD_GATEWAY);
                        }
                        return Ok(Json(
                            json!({"data":[{"id":"sol","supports_search_tool":false}]}),
                        ));
                    }
                    Ok(Json(json!({"data":[{"id":"astra"}],"models":[
                    {"slug":"astra","supports_search_tool":phase==0},
                    {"slug":"unlisted","supports_search_tool":true}
                ], "has_more":true,"last_id":"astra"})))
                }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let key = "test-model-discovery";
        let fetch = |launch| fetch_provider_models(&base, key, Some("responses"), None, launch);
        assert_eq!(fetch(true).await.unwrap().models.len(), 2);
        assert!(supported(&base, key, "responses", "astra"));
        assert!(!supported(&base, key, "responses", "unlisted"));
        phase.store(1, Ordering::Relaxed);
        assert!(fetch(false).await.is_err());
        assert!(supported(&base, key, "responses", "astra"));
        phase.store(2, Ordering::Relaxed);
        fetch(false).await.unwrap();
        assert!(!supported(&base, key, "responses", "astra"));
        task.abort();
    }
}
