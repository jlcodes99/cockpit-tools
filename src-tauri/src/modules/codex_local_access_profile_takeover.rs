// Codex Local Access：Profile inspection, takeover backup and restore operations。
// 通过 include! 保持原 modules::codex_local_access 作用域和私有调用关系。
fn apply_cost_delta_to_event(event: &mut CodexLocalAccessUsageEvent, delta: f64) {
    if !delta.is_finite() || delta == 0.0 {
        return;
    }
    event.estimated_cost_usd = (event.estimated_cost_usd + delta).max(0.0);
}

fn build_api_port_url(port: u16) -> String {
    format!("http://{CODEX_LOCAL_ACCESS_DEFAULT_CLIENT_URL_HOST}:{port}{CHAT_COMPLETIONS_PATH}")
}

fn build_base_url(port: u16) -> String {
    build_base_url_with_host(port, CodexLocalAccessClientBaseUrlHost::default())
}

fn client_base_url_host_text(host: CodexLocalAccessClientBaseUrlHost) -> &'static str {
    match host {
        CodexLocalAccessClientBaseUrlHost::Localhost => "localhost",
        CodexLocalAccessClientBaseUrlHost::Ipv4Loopback => "127.0.0.1",
    }
}

fn build_base_url_with_host(port: u16, host: CodexLocalAccessClientBaseUrlHost) -> String {
    format!("http://{}:{port}/v1", client_base_url_host_text(host))
}

fn build_collection_base_url(collection: &CodexLocalAccessCollection) -> String {
    build_base_url_with_host(collection.port, collection.client_base_url_host)
}

#[derive(Debug, Clone, Default)]
struct ProfileConfigInspection {
    config_attached: bool,
    model_provider: Option<String>,
    base_url: Option<String>,
    token_matched: bool,
}

fn profile_auth_path(profile_dir: &Path) -> PathBuf {
    profile_dir.join(CODEX_PROFILE_AUTH_FILE)
}

fn profile_config_path(profile_dir: &Path) -> PathBuf {
    profile_dir.join(CODEX_PROFILE_CONFIG_FILE)
}

fn normalize_profile_dir_key(profile_dir: &Path) -> String {
    profile_dir
        .to_string_lossy()
        .trim()
        .trim_end_matches(|item| item == '/' || item == '\\')
        .to_string()
}

fn read_optional_profile_file(path: &Path) -> Result<Option<String>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let content = std::fs::read_to_string(path).map_err(|e| {
        format!(
            "读取 Codex 配置文件失败: path={}, error={}",
            path.display(),
            e
        )
    })?;
    if path.file_name().and_then(|item| item.to_str()) == Some(CODEX_PROFILE_CONFIG_FILE) {
        let (normalized, _) =
            crate::modules::codex_config_format::normalize_codex_config_input(&content);
        Ok(Some(normalized))
    } else {
        Ok(Some(content))
    }
}

fn write_optional_profile_file(path: &Path, content: Option<&str>) -> Result<(), String> {
    match content {
        Some(content) => {
            let content = if path.file_name().and_then(|item| item.to_str())
                == Some(CODEX_PROFILE_CONFIG_FILE)
            {
                crate::modules::codex_config_format::normalize_config_toml_spacing(content)
            } else {
                content.to_string()
            };
            if path.file_name().and_then(|item| item.to_str()) == Some(CODEX_PROFILE_CONFIG_FILE) {
                crate::modules::codex_config_format::write_codex_config_toml_atomic(path, &content)
            } else {
                write_string_atomic(path, &content)
            }
        }
        None => {
            if path.exists() {
                std::fs::remove_file(path).map_err(|e| {
                    format!(
                        "删除 Codex 配置文件失败: path={}, error={}",
                        path.display(),
                        e
                    )
                })?;
            }
            Ok(())
        }
    }
}

fn is_codex_local_access_config_for_api_key(config_text: &str, api_key: &str) -> bool {
    let Ok(doc) = crate::modules::codex_config_format::read_codex_config_doc_from_str(config_text)
    else {
        return false;
    };
    let provider_selected = doc
        .get("model_provider")
        .and_then(|item| item.as_str())
        .map(str::trim)
        == Some(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID);
    if !provider_selected {
        return false;
    }

    doc.get("model_providers")
        .and_then(|item| item.as_table())
        .and_then(|providers| providers.get(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID))
        .and_then(|item| item.as_table())
        .and_then(|provider| provider.get("experimental_bearer_token"))
        .and_then(|item| item.as_str())
        .map(str::trim)
        == Some(api_key.trim())
}

pub(crate) fn is_cockpit_managed_local_access_config(config_text: &str) -> bool {
    let Ok(doc) = crate::modules::codex_config_format::read_codex_config_doc_from_str(config_text)
    else {
        return false;
    };
    is_cockpit_managed_local_access_doc(&doc)
}

fn is_cockpit_managed_local_access_doc(doc: &Document) -> bool {
    doc.get("model_provider")
        .and_then(|item| item.as_str())
        .map(str::trim)
        == Some(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID)
        && doc
            .get("model_providers")
            .and_then(|item| item.as_table())
            .and_then(|providers| providers.get(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID))
            .and_then(|item| item.as_table())
            .and_then(|provider| provider.get("experimental_bearer_token"))
            .and_then(|item| item.as_str())
            .is_some_and(|key| key.trim().starts_with("agt_codex_"))
}

fn normalize_profile_base_url_for_match(raw: Option<&str>) -> Option<String> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    let parsed = Url::parse(raw).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let port = parsed
        .port()
        .map(|value| format!(":{}", value))
        .unwrap_or_default();
    let path = parsed.path().trim_end_matches('/');
    Some(format!(
        "{}://{}{}{}",
        parsed.scheme().to_ascii_lowercase(),
        host,
        port,
        path
    ))
}

fn provider_has_nonempty_static_header(provider: &toml_edit::Table, header_name: &str) -> bool {
    let Some(headers) = provider.get("http_headers") else {
        return false;
    };
    if let Some(inline) = headers.as_inline_table() {
        return inline.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case(header_name)
                && value.as_str().is_some_and(|value| !value.trim().is_empty())
        });
    }
    headers.as_table().is_some_and(|table| {
        table.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case(header_name)
                && value.as_str().is_some_and(|value| !value.trim().is_empty())
        })
    })
}

fn profile_base_url_matches(actual: Option<&str>, expected: &str) -> bool {
    normalize_profile_base_url_for_match(actual)
        .zip(normalize_profile_base_url_for_match(Some(expected)))
        .map(|(actual, expected)| actual == expected)
        .unwrap_or(false)
}

/// Used by the blocking profile snapshot reader. The existing service runtime
/// owns the endpoint and key, so a manually named provider is not enough.
pub(crate) fn bound_oauth_prediction_route_matches(
    provider_id: &str,
    base_url: &str,
    bearer: &str,
) -> bool {
    if provider_id != CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID {
        return false;
    }
    let runtime = gateway_runtime().blocking_lock();
    runtime.collection.as_ref().is_some_and(|collection| {
        collection.enabled
            && normalize_optional_account_ref(collection.bound_oauth_account_id.as_deref()).is_some()
            && bearer == collection.api_key.trim()
            && profile_base_url_matches(Some(base_url), &build_collection_base_url(collection))
    })
}

fn inspect_local_access_profile_config(
    config_text: &str,
    expected_base_url: &str,
    expected_api_key: &str,
    uses_bound_oauth_auth: bool,
) -> Result<ProfileConfigInspection, String> {
    let doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(config_text)
        .map_err(|e| format!("解析 Codex config.toml 失败: {}", e))?;
    let model_provider = doc
        .get("model_provider")
        .and_then(|item| item.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let provider_table = doc
        .get("model_providers")
        .and_then(|item| item.as_table())
        .and_then(|providers| providers.get(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID))
        .and_then(|item| item.as_table());
    let base_url = provider_table
        .and_then(|table| table.get("base_url"))
        .and_then(|item| item.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let wire_api_matches = provider_table
        .and_then(|table| table.get("wire_api"))
        .and_then(|item| item.as_str())
        .map(str::trim)
        == Some("responses");
    let requires_openai_auth = provider_table
        .and_then(|table| table.get("requires_openai_auth"))
        .and_then(|item| item.as_bool());
    let imagegen_actor_authorized = provider_table.is_some_and(|table| {
        provider_has_nonempty_static_header(table, CODEX_IMAGEGEN_ACTOR_HEADER)
    });
    // 双路径：
    // - 绑定 OAuth：require_openai_auth=true（显示账号）+ actor（生图走本地，避免卡 Confirming）
    // - 纯 API Key：require_openai_auth=false + actor
    let auth_projection_matches = if uses_bound_oauth_auth {
        requires_openai_auth == Some(true) && imagegen_actor_authorized
    } else {
        requires_openai_auth == Some(false) && imagegen_actor_authorized
    };
    let token_matched = provider_table
        .and_then(|table| table.get("experimental_bearer_token"))
        .and_then(|item| item.as_str())
        .map(str::trim)
        == Some(expected_api_key.trim());
    let provider_selected =
        model_provider.as_deref() == Some(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID);
    let config_attached = provider_selected
        && provider_table.is_some()
        && profile_base_url_matches(base_url.as_deref(), expected_base_url)
        && wire_api_matches
        && auth_projection_matches
        && token_matched;

    Ok(ProfileConfigInspection {
        config_attached,
        model_provider,
        base_url,
        token_matched,
    })
}

fn inspect_local_access_profile_attachment(
    profile_dir: &Path,
    collection: Option<&CodexLocalAccessCollection>,
) -> CodexLocalAccessProfileAttachment {
    let profile_dir_text = normalize_profile_dir_key(profile_dir);
    let Some(collection) = collection else {
        return CodexLocalAccessProfileAttachment {
            profile_dir: profile_dir_text,
            attached: false,
            config_attached: false,
            auth_attached: false,
            model_provider: None,
            base_url: None,
            expected_base_url: None,
            error: None,
        };
    };

    let expected_base_url = build_collection_base_url(collection);
    let expected_api_key = collection.api_key.trim();
    let has_bound_oauth =
        normalize_optional_account_ref(collection.bound_oauth_account_id.as_deref()).is_some();
    let mut attachment = CodexLocalAccessProfileAttachment {
        profile_dir: profile_dir_text,
        attached: false,
        config_attached: false,
        auth_attached: false,
        model_provider: None,
        base_url: None,
        expected_base_url: Some(expected_base_url.clone()),
        error: None,
    };

    let auth_text = match read_optional_profile_file(&profile_auth_path(profile_dir)) {
        Ok(content) => content,
        Err(error) => {
            attachment.error = Some(error);
            None
        }
    };
    let uses_bound_oauth_auth = auth_text
        .as_deref()
        .is_some_and(|text| has_bound_oauth && is_codex_oauth_auth_text(text));
    attachment.auth_attached = auth_text.as_deref().is_some_and(|text| {
        uses_bound_oauth_auth || is_codex_local_access_auth_text(text, expected_api_key)
    });

    match crate::modules::codex_config_format::load_codex_config_doc(&profile_config_path(profile_dir))
        .map(|mut doc| crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc))
    {
        Ok(config_text) if !config_text.trim().is_empty() => match inspect_local_access_profile_config(
            &config_text,
            &expected_base_url,
            expected_api_key,
            uses_bound_oauth_auth,
        ) {
            Ok(inspection) => {
                attachment.config_attached = inspection.config_attached;
                attachment.model_provider = inspection.model_provider;
                attachment.base_url = inspection.base_url;
                if !inspection.token_matched && attachment.config_attached {
                    attachment.error = Some("Codex API 服务接管密钥不匹配".to_string());
                }
            }
            Err(error) => {
                attachment.error = Some(match attachment.error.take() {
                    Some(existing) => format!("{}；{}", existing, error),
                    None => error,
                });
            }
        },
        Ok(_) => {}
        Err(error) => {
            attachment.error = Some(match attachment.error.take() {
                Some(existing) => format!("{}；{}", existing, error),
                None => error,
            });
        }
    }

    attachment.attached = attachment.config_attached;
    attachment
}

fn provider_header_value(
    provider: &toml_edit::Table,
    header_name: &str,
) -> Option<toml_edit::Value> {
    let headers = provider.get("http_headers")?;
    if let Some(headers) = headers.as_inline_table() {
        return headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(header_name))
            .map(|(_, value)| value.clone());
    }
    headers.as_table().and_then(|headers| {
        headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(header_name))
            .and_then(|(_, item)| item.as_value().cloned())
    })
}

fn set_provider_header_value(
    provider: &mut toml_edit::Table,
    header_name: &str,
    header_value: toml_edit::Value,
) {
    if provider.get("http_headers").is_none() {
        provider["http_headers"] =
            toml_edit::Item::Value(toml_edit::Value::InlineTable(toml_edit::InlineTable::new()));
    }
    let headers = provider
        .get_mut("http_headers")
        .expect("http_headers should exist after initialization");
    if let Some(headers) = headers.as_inline_table_mut() {
        headers.insert(header_name, header_value);
    } else if let Some(headers) = headers.as_table_mut() {
        headers[header_name] = toml_edit::Item::Value(header_value);
    }
}

fn is_loopback_realtime_sideband_url(base: &str) -> bool {
    url::Url::parse(base).ok().is_some_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
    })
}

fn has_managed_realtime_sideband_override(doc: &Document) -> bool {
    doc.get("model_providers")
        .and_then(|item| item.get(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID))
        .and_then(|item| item.get("base_url"))
        .and_then(|item| item.as_str())
        .is_some_and(|base| managed_realtime_sideband_matches(doc, base))
}

fn loopback_realtime_urls_match(a: &str, b: &str) -> bool {
    if a.trim_end_matches('/') == b.trim_end_matches('/') {
        return true;
    }
    let (Ok(mut left), Ok(right)) = (url::Url::parse(a), url::Url::parse(b)) else {
        return false;
    };
    matches!(left.host_str(), Some("localhost" | "127.0.0.1"))
        && matches!(right.host_str(), Some("localhost" | "127.0.0.1"))
        && left.set_host(right.host_str()).is_ok()
        && left.as_str().trim_end_matches('/') == right.as_str().trim_end_matches('/')
}

fn managed_realtime_sideband_matches(doc: &Document, base: &str) -> bool {
    doc.get("experimental_realtime_webrtc_call_base_url").is_none()
        && is_loopback_realtime_sideband_url(base)
        && doc
            .get("experimental_realtime_ws_base_url")
            .and_then(|item| item.as_str())
            .is_some_and(|sideband| loopback_realtime_urls_match(sideband, base))
}

pub(crate) fn remove_api_service_overrides_for_account_switch(profile_dir: &Path, doc: &mut Document) {
    use crate::modules::codex_model_catalog_capabilities as catalog;
    use crate::modules::codex_speed::{CLIENT_SERVICE_TIER_HEADER, CLIENT_SERVICE_TIER_VALUE};

    if doc
        .get("preferred_auth_method")
        .and_then(|item| item.as_str())
        .is_some_and(|item| item.trim().eq_ignore_ascii_case("apikey"))
    {
        doc.remove("preferred_auth_method");
    }
    let owned_discovery = catalog::remove_managed_api_service_discovery(doc);
    let Some(provider) = doc
        .get("model_providers")
        .and_then(|providers| providers.get(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID))
        .and_then(|item| item.as_table())
    else {
        return;
    };
    let Some(base_url) = provider.get("base_url").and_then(|item| item.as_str()) else {
        return;
    };
    let was_managed = is_cockpit_managed_local_access_doc(doc)
        && is_loopback_realtime_sideband_url(base_url);
    let legacy_base = if !was_managed
        && doc.get("model_provider").and_then(|item| item.as_str())
            == Some(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID)
        && !is_loopback_realtime_sideband_url(base_url)
        && (owned_discovery || provider_header_value(provider, CLIENT_SERVICE_TIER_HEADER)
            .as_ref()
            .and_then(toml_edit::Value::as_str)
            == Some(CLIENT_SERVICE_TIER_VALUE))
    {
        // Older versions could replace the provider's base before doing any cleanup.
        // The takeover record can still identify that profile's former loopback endpoint.
        recorded_takeover_realtime_base(profile_dir)
    } else {
        None
    };
    let previous_base = if was_managed {
        base_url
    } else if let Some(base) = legacy_base.as_deref() {
        base
    } else {
        return;
    };
    let remove_catalog = api_service_catalog_matches_provider(provider, previous_base);
    let remove_sideband = managed_realtime_sideband_matches(doc, previous_base)
        || (was_managed && profile_has_managed_realtime_sideband(profile_dir, doc).unwrap_or(false));
    if remove_sideband {
        doc.remove("experimental_realtime_ws_base_url");
    }
    let provider = doc["model_providers"][CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID]
        .as_table_mut()
        .expect("checked API Service provider table");
    if remove_catalog {
        provider.remove("model_catalog_url");
    }
    if was_managed || legacy_base.is_some() {
        provider.remove("supports_standalone_web_search");
    }
    if let Some(headers) = provider.get_mut("http_headers").and_then(|item| item.as_table_like_mut()) {
        let owned_keys: Vec<_> = headers
            .iter()
            .filter(|(key, item)| {
                key.eq_ignore_ascii_case(native_api::acp_local_history::PROFILE_HEADER)
                    || (key.eq_ignore_ascii_case(CLIENT_SERVICE_TIER_HEADER)
                        && item.as_str() == Some(CLIENT_SERVICE_TIER_VALUE))
            })
            .map(|(key, _)| key.to_owned())
            .collect();
        let removed_header = !owned_keys.is_empty();
        for key in owned_keys {
            headers.remove(&key);
        }
        if removed_header && headers.is_empty() {
            provider.remove("http_headers");
        }
    }
}

pub(crate) fn has_managed_voice_gateway_config(config_text: &str) -> bool {
    if !is_cockpit_managed_local_access_config(config_text) {
        return false;
    }
    let Ok(doc) = crate::modules::codex_config_format::read_codex_config_doc_from_str(config_text) else {
        return false;
    };
    doc.get("experimental_realtime_webrtc_call_base_url").is_none()
        && has_managed_realtime_sideband_override(&doc)
}

const LOCAL_ACCESS_CLIENT_RETRY_KEYS: [&str; 2] = ["request_max_retries", "stream_max_retries"];

fn api_service_catalog_matches_provider(provider: &toml_edit::Table, base: &str) -> bool {
    provider
        .get("model_catalog_url")
        .and_then(|item| item.as_str())
        .is_some_and(|url| {
            crate::modules::codex_model_catalog_capabilities::matches_api_service_catalog_url(
                url, base,
            )
        })
}

fn provider_uses_api_service_catalog(provider: &toml_edit::Table) -> bool {
    provider
        .get("base_url")
        .and_then(|item| item.as_str())
        .is_some_and(|base| api_service_catalog_matches_provider(provider, base))
}

fn managed_local_access_client_retry_value(key: &str, _supports_websockets: bool) -> i64 {
    match key {
        "stream_max_retries" => 2,
        "request_max_retries" => 1,
        _ => 0,
    }
}

fn is_managed_local_access_client_retry_value(provider: &toml_edit::Table, key: &str) -> bool {
    provider
        .get(key)
        .and_then(|item| item.as_integer())
        .is_some_and(|current| is_any_managed_local_access_client_retry_value(key, current))
}

fn is_any_managed_local_access_client_retry_value(key: &str, current: i64) -> bool {
    match key {
        "stream_max_retries" => matches!(current, 0 | 1 | 2),
        "request_max_retries" => matches!(current, 0 | 1),
        _ => false,
    }
}

fn apply_local_access_client_retry_policy(
    provider: &mut toml_edit::Table,
    supports_websockets: bool,
) -> bool {
    reconcile_local_access_client_retry_policy(provider, supports_websockets)
}

/// Allow bounded client recovery on either transport. Upgrade historical
/// Cockpit values and fill missing entries while retaining user overrides.
fn reconcile_local_access_client_retry_policy(
    provider: &mut toml_edit::Table,
    supports_websockets: bool,
) -> bool {
    let mut changed = false;
    for key in LOCAL_ACCESS_CLIENT_RETRY_KEYS {
        let target = managed_local_access_client_retry_value(key, supports_websockets);
        let should_update = match provider.get(key) {
            None => true,
            Some(item) => item.as_integer().is_some_and(|current| {
                current != target && is_any_managed_local_access_client_retry_value(key, current)
            }),
        };
        if should_update {
            provider[key] = value(target);
            changed = true;
        }
    }
    changed
}

fn remove_codex_local_access_config(config_text: &str) -> Result<String, String> {
    remove_codex_local_access_config_with_realtime_ownership(config_text, false)
}

fn remove_codex_local_access_config_with_realtime_ownership(
    config_text: &str,
    managed_realtime_sideband: bool,
) -> Result<String, String> {
    if config_text.trim().is_empty() {
        return Ok(String::new());
    }

    let mut doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(config_text)
        .map_err(|e| format!("解析 Codex config.toml 失败: {}", e))?;
    if doc
        .get("model_provider")
        .and_then(|item| item.as_str())
        .map(str::trim)
        != Some(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID)
    {
        return Ok(config_text.to_string());
    }

    if has_managed_realtime_sideband_override(&doc) || managed_realtime_sideband {
        doc.remove("experimental_realtime_ws_base_url");
    }
    crate::modules::codex_model_catalog_capabilities::remove_managed_api_service_discovery(&mut doc);
    let _ = doc.remove("model_provider");
    if doc
        .get("model_catalog_json")
        .and_then(|item| item.as_str())
        .is_some_and(is_cockpit_managed_model_catalog_name)
    {
        let _ = doc.remove("model_catalog_json");
    }

    // 保留 [model_providers.codex_local_access] 基础结构供历史会话回放，仅清理受管临时 headers
    if let Some(model_providers) = doc.get_mut("model_providers").and_then(|item| item.as_table_mut()) {
        if let Some(provider) = model_providers
            .get_mut(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID)
            .and_then(|item| item.as_table_mut())
        {
            // The bearer token is generated and managed by Cockpit's takeover;
            // keep the provider definition for history replay, but never leave
            // the temporary credential active after detaching the takeover.
            let _ = provider.remove("experimental_bearer_token");
            let _ = provider.remove("supports_standalone_web_search");
            if provider_uses_api_service_catalog(provider) {
                provider.remove("model_catalog_url");
            }
            for key in LOCAL_ACCESS_CLIENT_RETRY_KEYS {
                if is_managed_local_access_client_retry_value(provider, key) {
                    let _ = provider.remove(key);
                }
            }
            let remove_headers = provider
                .get_mut("http_headers")
                .map(|headers| {
                    if let Some(headers) = headers.as_inline_table_mut() {
                        let managed_keys = headers
                            .iter()
                            .filter(|(key, _)| {
                                key.eq_ignore_ascii_case(CODEX_IMAGEGEN_ACTOR_HEADER)
                                    || key.eq_ignore_ascii_case(
                                        CODEX_LOCAL_ACCESS_DISABLE_HOSTED_IMAGE_GENERATION_HEADER,
                                    )
                                    || key.eq_ignore_ascii_case(
                                        codex_account::CODEX_CLIENT_INSTANCE_ID_HEADER,
                                    )
                                    || key.eq_ignore_ascii_case(native_api::acp_local_history::PROFILE_HEADER)
                                    || key.eq_ignore_ascii_case(crate::modules::codex_speed::CLIENT_SERVICE_TIER_HEADER)
                            })
                            .map(|(key, _)| key.to_string())
                            .collect::<Vec<_>>();
                        for key in managed_keys {
                            let _ = headers.remove(&key);
                        }
                        headers.is_empty()
                    } else if let Some(headers) = headers.as_table_mut() {
                        let managed_keys = headers
                            .iter()
                            .filter(|(key, _)| {
                                key.eq_ignore_ascii_case(CODEX_IMAGEGEN_ACTOR_HEADER)
                                    || key.eq_ignore_ascii_case(
                                        CODEX_LOCAL_ACCESS_DISABLE_HOSTED_IMAGE_GENERATION_HEADER,
                                    )
                                    || key.eq_ignore_ascii_case(
                                        codex_account::CODEX_CLIENT_INSTANCE_ID_HEADER,
                                    )
                                    || key.eq_ignore_ascii_case(native_api::acp_local_history::PROFILE_HEADER)
                                    || key.eq_ignore_ascii_case(crate::modules::codex_speed::CLIENT_SERVICE_TIER_HEADER)
                            })
                            .map(|(key, _)| key.to_string())
                            .collect::<Vec<_>>();
                        for key in managed_keys {
                            let _ = headers.remove(&key);
                        }
                        headers.is_empty()
                    } else {
                        false
                    }
                })
                .unwrap_or(false);
            if remove_headers {
                let _ = provider.remove("http_headers");
            }
        }
    }

    Ok(crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc))
}

fn restore_config_toml_from_takeover_backup(
    current_config: Option<&str>,
    backup_config: Option<&str>,
) -> Result<Option<String>, String> {
    restore_config_toml_from_takeover_backup_with_realtime_ownership(
        current_config,
        backup_config,
        false,
    )
}

fn restore_profile_config_toml_from_takeover_backup(
    profile_dir: &Path,
    current_config: Option<&str>,
    backup_config: Option<&str>,
) -> Result<Option<String>, String> {
    let managed_realtime_sideband = current_config
        .map(crate::modules::codex_config_format::read_codex_config_doc_from_str)
        .transpose()?
        .map(|doc| profile_has_managed_realtime_sideband(profile_dir, &doc))
        .transpose()?
        .unwrap_or(false);
    let restored = restore_config_toml_from_takeover_backup_with_realtime_ownership(
        current_config,
        backup_config,
        managed_realtime_sideband,
    )?;
    // Old takeover backups must not resurrect the retired speed-only catalog.
    let Some(content) = restored.as_deref() else { return Ok(None); };
    let mut doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(content)?;
    if crate::modules::codex_model_catalog_capabilities::remove_legacy_references(profile_dir, &mut doc) {
        return Ok(Some(crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc)));
    }
    Ok(restored)
}

fn restore_config_toml_from_takeover_backup_with_realtime_ownership(
    current_config: Option<&str>,
    backup_config: Option<&str>,
    managed_realtime_sideband: bool,
) -> Result<Option<String>, String> {
    let current_config = current_config.unwrap_or_default();
    let mut current_doc = if current_config.trim().is_empty() {
        Document::new()
    } else {
        crate::modules::codex_config_format::read_codex_config_doc_from_str(current_config)
            .map_err(|e| format!("解析当前 Codex config.toml 失败: {}", e))?
    };
    let mut backup_doc = match backup_config.filter(|content| !content.trim().is_empty()) {
        Some(content) => Some(
            crate::modules::codex_config_format::read_codex_config_doc_from_str(content)
                .map_err(|e| format!("解析 Codex API 服务接管备份 config.toml 失败: {}", e))?,
        ),
        None => None,
    };
    if backup_doc
        .as_ref()
        .and_then(|doc| doc.get("model_catalog_json"))
        .and_then(|item| item.as_str())
        .is_some_and(is_cockpit_managed_model_catalog_name)
    {
        if let Some(doc) = backup_doc.as_mut() {
            let _ = doc.remove("model_catalog_json");
        }
    }

    let current_selected_local_access = current_doc
        .get("model_provider")
        .and_then(|item| item.as_str())
        .map(str::trim)
        == Some(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID);
    let current_uses_local_catalog = current_doc
        .get("model_catalog_json")
        .and_then(|item| item.as_str())
        .is_some_and(is_cockpit_managed_model_catalog_name);
    if current_selected_local_access {
        // Restore only settings that still have our managed value. Preserve a
        // user's custom value or deletion instead of replaying a backup.
        let managed_retry_keys: Vec<_> = LOCAL_ACCESS_CLIENT_RETRY_KEYS.into_iter()
            .filter(|key| current_doc.get("model_providers")
                .and_then(|providers| providers.get(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID))
                .and_then(|provider| provider.as_table())
                .is_some_and(|provider| is_managed_local_access_client_retry_value(provider, key)))
            .collect();
        let restore_realtime_sideband = has_managed_realtime_sideband_override(&current_doc)
            || managed_realtime_sideband;
        let restore_catalog_url = current_doc
            .get("model_providers")
            .and_then(|providers| providers.get(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID))
            .and_then(|item| item.as_table())
            .is_some_and(provider_uses_api_service_catalog);
        let cleaned = remove_codex_local_access_config_with_realtime_ownership(
            &crate::modules::codex_config_format::codex_config_doc_to_string(&mut current_doc),
            restore_realtime_sideband,
        )?;
        current_doc = if cleaned.trim().is_empty() {
            Document::new()
        } else {
            crate::modules::codex_config_format::read_codex_config_doc_from_str(&cleaned)
                .map_err(|e| format!("解析清理后的 Codex config.toml 失败: {}", e))?
        };

        if restore_realtime_sideband {
            if let Some(original) = backup_doc
                .as_ref()
                .and_then(|doc| doc.get("experimental_realtime_ws_base_url"))
            {
                current_doc["experimental_realtime_ws_base_url"] = original.clone();
            }
        }

        if let Some(backup_provider) = backup_doc
            .as_ref()
            .and_then(|doc| doc.get("model_providers"))
            .and_then(|item| item.as_table())
            .and_then(|providers| providers.get(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID))
            .and_then(|item| item.as_table())
        {
            if current_doc.get("model_providers").is_none() {
                current_doc["model_providers"] = toml_edit::table();
            }
            let providers = current_doc["model_providers"]
                .as_table_mut()
                .ok_or("config.toml 中 model_providers 不是合法表结构")?;
            if !providers.contains_key(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID) {
                providers[CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID] = toml_edit::table();
            }
            let provider = providers[CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID]
                .as_table_mut()
                .ok_or("config.toml 中 codex_local_access provider 不是合法表结构")?;
            provider.remove("supports_standalone_web_search");
            for key in [
                "name",
                "base_url",
                "wire_api",
                "requires_openai_auth",
                "experimental_bearer_token",
                "supports_websockets",
                "supports_standalone_web_search",
            ] {
                if let Some(item) = backup_provider.get(key) {
                    provider[key] = item.clone();
                }
            }
            if restore_catalog_url {
                if let Some(item) = backup_provider.get("model_catalog_url") {
                    provider["model_catalog_url"] = item.clone();
                }
            }
            for header_name in [
                CODEX_IMAGEGEN_ACTOR_HEADER,
                CODEX_LOCAL_ACCESS_DISABLE_HOSTED_IMAGE_GENERATION_HEADER,
                codex_account::CODEX_CLIENT_INSTANCE_ID_HEADER,
                crate::modules::codex_speed::CLIENT_SERVICE_TIER_HEADER,
            ] {
                if let Some(header_value) = provider_header_value(backup_provider, header_name) {
                    set_provider_header_value(provider, header_name, header_value);
                }
            }
            for key in managed_retry_keys {
                if let Some(item) = backup_provider.get(key) {
                    provider[key] = item.clone();
                }
            }
        }

        if let Some(model_provider) = backup_doc
            .as_ref()
            .and_then(|doc| doc.get("model_provider"))
        {
            current_doc["model_provider"] = model_provider.clone();
        }
    }

    if current_uses_local_catalog {
        match backup_doc
            .as_ref()
            .and_then(|doc| doc.get("model_catalog_json"))
        {
            Some(item) => current_doc["model_catalog_json"] = item.clone(),
            None => {
                let _ = current_doc.remove("model_catalog_json");
            }
        }
    }

    // 迁移旧接管记录：恢复仍有效的用户设置，禁止从备份复活已移除的开关。
    cleanup_legacy_compaction_overrides(&mut current_doc, backup_doc.as_ref());

    let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut current_doc);
    if content.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(content))
    }
}

/// 清理旧受管开关，并恢复旧接管曾移除的 token_budget；其它 features 原样保留。
/// remote_compaction_v2 无论备份原值如何都不重放，当前用户显式设置的 true 也不覆盖。
fn cleanup_legacy_compaction_overrides(current_doc: &mut Document, backup_doc: Option<&Document>) {
    let backup_remote_compaction = backup_doc
        .and_then(|doc| doc.get("features"))
        .and_then(|item| item.get("remote_compaction_v2"))
        .and_then(|item| item.as_bool());
    // 备份本就为 false 时无法断定是工具写入，保留用户的当前配置。
    let had_legacy_override = backup_doc.is_some()
        && backup_remote_compaction != Some(false)
        && codex_account::remove_legacy_remote_compaction_override(current_doc);
    let backup_token_budget = backup_doc
        .and_then(|doc| doc.get("features"))
        .and_then(|item| item.get("token_budget"))
        .cloned();
    let current_token_budget = current_doc
        .get("features")
        .and_then(|item| item.get("token_budget"));
    // 当前值未被旧开关标记为受管时，保留用户在接管期间的新设置。
    if !had_legacy_override || current_token_budget.is_some() {
        return;
    }
    if let Some(original) = backup_token_budget {
        if current_doc.get("features").is_none() {
            current_doc["features"] = toml_edit::table();
        }
        if let Some(features) = current_doc
            .get_mut("features")
            .and_then(|item| item.as_table_mut())
        {
            features["token_budget"] = original;
        }
    }
}

fn is_codex_local_access_auth_text(auth_text: &str, api_key: &str) -> bool {
    let api_key = api_key.trim();
    if api_key.is_empty() {
        return false;
    }

    let Ok(value) = serde_json::from_str::<Value>(auth_text) else {
        return false;
    };
    let auth_mode = value
        .get("auth_mode")
        .and_then(Value::as_str)
        .map(str::trim)
        .map(str::to_ascii_lowercase);
    let openai_api_key = value
        .get("OPENAI_API_KEY")
        .and_then(Value::as_str)
        .map(str::trim);

    auth_mode.as_deref() == Some("apikey")
        && openai_api_key
            .map(|key| key == api_key || key.starts_with("agt_codex_"))
            .unwrap_or(false)
}

fn is_exact_codex_local_access_auth_text(auth_text: &str, api_key: &str) -> bool {
    let api_key = api_key.trim();
    if api_key.is_empty() {
        return false;
    }
    let Ok(value) = serde_json::from_str::<Value>(auth_text) else {
        return false;
    };
    value
        .get("auth_mode")
        .and_then(Value::as_str)
        .is_some_and(|mode| mode.trim().eq_ignore_ascii_case("apikey"))
        && value
            .get("OPENAI_API_KEY")
            .and_then(Value::as_str)
            .is_some_and(|key| key.trim() == api_key)
}

fn is_codex_oauth_auth_text(auth_text: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(auth_text) else {
        return false;
    };
    value
        .get("tokens")
        .and_then(|tokens| tokens.get("id_token"))
        .and_then(Value::as_str)
        .is_some_and(|token| !token.trim().is_empty())
}

impl CodexLocalAccessTakeoverBackups {
    fn profile_backup_is_uncertain(&self, profile_key: &str) -> bool {
        self.unreadable_profiles.iter().any(|profile| {
            profile
                .get("profileDir")
                .and_then(Value::as_str)
                .map(|dir| normalize_profile_dir_key(Path::new(dir)))
                .is_none_or(|dir| dir.is_empty() || dir == profile_key)
        })
    }
}

fn read_takeover_backups(path: &Path) -> Result<CodexLocalAccessTakeoverBackups, String> {
    let mut backups = CodexLocalAccessTakeoverBackups {
        version: CODEX_LOCAL_ACCESS_TAKEOVER_BACKUP_VERSION,
        ..Default::default()
    };
    let content = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(error)
            if error.kind() == std::io::ErrorKind::NotFound
                && std::fs::symlink_metadata(path)
                    .is_err_and(|metadata_error| metadata_error.kind() == std::io::ErrorKind::NotFound) =>
        {
            return Ok(backups);
        }
        Err(error) => return Err(format!("读取 Codex API 服务接管备份失败: {error}")),
    };
    // Keep an unreadable file at its original path. A later retry must continue
    // to distinguish unreadable backups from a file that never existed.
    let mut file: Map<String, Value> = serde_json::from_str(&content).map_err(|error| {
        format!(
            "Codex API 服务接管备份无法读取，已保留原文件: path={}, line={}, column={}",
            path.display(),
            error.line(),
            error.column()
        )
    })?;
    let Some(Value::Array(profiles)) = file.remove("profiles") else {
        return Err(format!(
            "Codex API 服务接管备份缺少有效的 profiles 列表，已保留原文件: path={}",
            path.display()
        ));
    };
    for (index, profile) in profiles.into_iter().enumerate() {
        match CodexLocalAccessProfileTakeoverBackup::deserialize(&profile) {
            Ok(backup) if !normalize_profile_dir_key(Path::new(&backup.profile_dir)).is_empty() => {
                backups.profiles.push(backup);
            }
            _ => {
                logger::log_codex_api_warn(&format!(
                    "Codex API 服务接管备份条目无法读取，已保留原条目: path={}, index={index}",
                    path.display()
                ));
                backups.unreadable_profiles.push(profile);
            }
        }
    }
    Ok(backups)
}

fn load_takeover_backups() -> Result<CodexLocalAccessTakeoverBackups, String> {
    read_takeover_backups(&local_access_takeover_backups_path()?)
}

fn save_takeover_backups(backups: &CodexLocalAccessTakeoverBackups) -> Result<(), String> {
    write_takeover_backups(&local_access_takeover_backups_path()?, backups)
}

fn write_takeover_backups(
    path: &Path,
    backups: &CodexLocalAccessTakeoverBackups,
) -> Result<(), String> {
    if backups.profiles.is_empty() && backups.unreadable_profiles.is_empty() {
        if path.exists() {
            std::fs::remove_file(path)
                .map_err(|e| format!("删除 Codex API 服务接管备份失败: {}", e))?;
        }
        return Ok(());
    }

    let mut profiles = backups
        .profiles
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("序列化 Codex API 服务接管备份条目失败: {e}"))?;
    profiles.extend(backups.unreadable_profiles.iter().cloned());
    let content = serde_json::to_string_pretty(&serde_json::json!({
        "version": backups.version,
        "profiles": profiles,
    }))
    .map_err(|e| format!("序列化 Codex API 服务接管备份失败: {}", e))?;
    write_string_atomic(path, &content)
        .map_err(|e| format!("写入 Codex API 服务接管备份失败: {}", e))
}

fn save_profile_takeover_backup(profile_dir: &Path, api_key: &str) -> Result<(), String> {
    let profile_key = normalize_profile_dir_key(profile_dir);
    if profile_key.is_empty() {
        return Err("Codex API 服务接管目录为空".to_string());
    }

    let config_toml = read_optional_profile_file(&profile_config_path(profile_dir))?;
    let mut backups = load_takeover_backups()?;
    if backups.profile_backup_is_uncertain(&profile_key) {
        return Err("Codex API 服务接管备份条目无法读取，已保留现有凭据".to_string());
    }
    let existing_backup = backups
        .profiles
        .iter_mut()
        .find(|item| item.profile_dir == profile_key);

    if config_toml
        .as_deref()
        .map(|content| {
            is_codex_local_access_config_for_api_key(content, api_key)
                || is_cockpit_managed_local_access_config(content)
        })
        .unwrap_or(false)
    {
        if existing_backup.is_none() {
            logger::log_codex_api_warn(&format!(
                "Codex API 服务接管前发现目标目录已绑定运行时 provider，未把该状态保存为恢复备份: profile_dir={}",
                profile_key
            ));
        }
        return Ok(());
    }

    let auth_json = read_optional_profile_file(&profile_auth_path(profile_dir))?;
    let now = now_ms();
    match existing_backup {
        Some(existing) => {
            existing.auth_json = auth_json;
            existing.config_toml = config_toml;
            existing.updated_at = now;
        }
        None => backups
            .profiles
            .push(CodexLocalAccessProfileTakeoverBackup {
                profile_dir: profile_key,
                auth_json,
                config_toml,
                created_at: now,
                updated_at: now,
            }),
    }

    backups.version = CODEX_LOCAL_ACCESS_TAKEOVER_BACKUP_VERSION;
    save_takeover_backups(&backups)
}

fn cleanup_profile_takeover_artifacts(profile_dir: &Path) -> Result<bool, String> {
    let mut changed = false;
    for (file_name, label) in [
        (TAKEOVER_OWNERSHIP_FILE, "Codex API ownership record"),
        (
            CODEX_LOCAL_ACCESS_AUTH_PROJECTION_FILE,
            "Codex API 服务账号投影",
        ),
        (
            CODEX_LOCAL_ACCESS_MODEL_CATALOG_FILE,
            "Codex API 服务模型目录",
        ),
        (CODEX_MODEL_CACHE_FILE, "Codex 模型缓存"),
    ] {
        let path = profile_dir.join(file_name);
        match std::fs::remove_file(&path) {
            Ok(()) => changed = true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "删除{}失败: path={}, error={}",
                    label,
                    path.display(),
                    error
                ))
            }
        }
    }
    Ok(changed)
}

fn restore_profile_takeover_backup(
    backup: &CodexLocalAccessProfileTakeoverBackup,
    api_key: &str,
    allow_rotated_managed_key: bool,
) -> Result<bool, String> {
    let profile_dir = PathBuf::from(&backup.profile_dir);
    let config_path = profile_config_path(&profile_dir);
    let auth_path = profile_auth_path(&profile_dir);
    let current_config = read_optional_profile_file(&config_path)?;
    let current_auth = read_optional_profile_file(&auth_path)?;
    if let Some(config) = current_config.as_deref() {
        let doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(config)?;
        if recorded_takeover_ownership_matches(&profile_dir, &doc)? == Some(false) {
            return Ok(false);
        }
    } else if profile_dir.join(TAKEOVER_OWNERSHIP_FILE).exists() {
        return Ok(false);
    }
    let config_is_managed = current_config
        .as_deref()
        .map(|content| {
            is_codex_local_access_config_for_api_key(content, api_key)
                || (allow_rotated_managed_key && is_cockpit_managed_local_access_config(content))
        })
        .unwrap_or(false);
    let api_key_auth_is_managed = current_auth
        .as_deref()
        .map(|content| {
            is_exact_codex_local_access_auth_text(content, api_key)
                || (allow_rotated_managed_key && is_codex_local_access_auth_text(content, api_key))
        })
        .unwrap_or(false);
    let oauth_auth_is_managed = if config_is_managed {
        current_auth
            .as_deref()
            .map(|auth| {
                codex_account::preserve_owned_oauth_auth_for_runtime(
                    &profile_dir,
                    CODEX_LOCAL_ACCESS_RUNTIME_ACCOUNT_ID,
                    auth,
                )
            })
            .transpose()?
            .unwrap_or(false)
    } else {
        false
    };
    let auth_is_managed = api_key_auth_is_managed || oauth_auth_is_managed;

    if !config_is_managed && !auth_is_managed {
        return Ok(false);
    }

    let restored_config = restore_profile_config_toml_from_takeover_backup(
        &profile_dir,
        current_config.as_deref(),
        backup.config_toml.as_deref(),
    )?;
    // A user may have signed in independently while keeping the local provider.
    // Restore only credentials that still belong to this takeover.
    if auth_is_managed {
        let restored_auth = backup
            .auth_json
            .as_deref()
            .map(|auth| {
                codex_account::resolve_oauth_auth_backup_for_restore(auth, current_auth.as_deref())
            })
            .transpose()?;
        write_optional_profile_file(&auth_path, restored_auth.as_deref())?;
    }
    write_optional_profile_file(&config_path, restored_config.as_deref())?;
    let _ = cleanup_profile_takeover_artifacts(&profile_dir)?;
    Ok(true)
}

fn cleanup_profile_takeover_without_backup(
    profile_dir: &Path,
    api_key: &str,
    allow_rotated_managed_key: bool,
) -> Result<bool, String> {
    let backups = load_takeover_backups()?;
    if backups.profile_backup_is_uncertain(&normalize_profile_dir_key(profile_dir)) {
        return Ok(false);
    }
    cleanup_profile_takeover_with_confirmed_no_backup(profile_dir, api_key, allow_rotated_managed_key)
}

fn cleanup_profile_takeover_with_confirmed_no_backup(
    profile_dir: &Path,
    api_key: &str,
    allow_rotated_managed_key: bool,
) -> Result<bool, String> {
    let config_path = profile_config_path(profile_dir);
    let auth_path = profile_auth_path(profile_dir);
    let mut changed = false;
    let mut managed = false;

    if allow_rotated_managed_key && profile_dir.join(TAKEOVER_OWNERSHIP_FILE).exists() {
        let doc = crate::modules::codex_config_format::load_codex_config_doc(&config_path)?;
        if recorded_takeover_ownership_matches(profile_dir, &doc)? != Some(true) {
            return Ok(false);
        }
    }

    if let Some(config_text) = read_optional_profile_file(&config_path)? {
        if is_codex_local_access_config_for_api_key(&config_text, api_key)
            || (allow_rotated_managed_key && is_cockpit_managed_local_access_config(&config_text))
        {
            managed = true;
            let doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(&config_text)?;
            let managed_realtime_sideband = profile_has_managed_realtime_sideband(profile_dir, &doc)?;
            let cleaned = remove_codex_local_access_config_with_realtime_ownership(
                &config_text, managed_realtime_sideband,
            )?;
            let cleaned_content = if cleaned.trim().is_empty() {
                None
            } else {
                Some(cleaned)
            };
            write_optional_profile_file(&config_path, cleaned_content.as_deref())?;
            changed = true;
        }
    }

    if let Some(auth_text) = read_optional_profile_file(&auth_path)? {
        if is_exact_codex_local_access_auth_text(&auth_text, api_key)
            || (allow_rotated_managed_key && is_codex_local_access_auth_text(&auth_text, api_key))
        {
            managed = true;
            write_optional_profile_file(&auth_path, None)?;
            changed = true;
        }
    }

    if managed && cleanup_profile_takeover_artifacts(profile_dir)? {
        changed = true;
    }

    Ok(changed)
}

fn restore_takeover_profiles_after_disable(
    collection: &CodexLocalAccessCollection,
) -> Result<(), String> {
    restore_takeover_profiles_after_disable_checked(collection, || Ok(()))
}

fn restore_takeover_profiles_after_disable_checked(
    collection: &CodexLocalAccessCollection,
    check: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    restore_takeover_profiles_after_disable_with_projects(collection, check, false).map(|_| ())
}

fn restore_takeover_profiles_after_disable_with_projects(
    collection: &CodexLocalAccessCollection,
    check: impl Fn() -> Result<(), String>,
    prepare_projects: bool,
) -> Result<bool, String> {
    check()?;
    let mut backups = load_takeover_backups()?;
    let default_profile = codex_account::get_codex_home();
    let default_key = normalize_profile_dir_key(&default_profile);
    let protect_default_profile = account::is_dev_profile();
    if !protect_default_profile && !collection.enabled {
        wsl::restore();
    }
    let mut target_profiles = collect_local_access_profile_takeover_dirs()
        .into_iter()
        .map(|profile_dir| (normalize_profile_dir_key(&profile_dir), profile_dir))
        .collect::<HashMap<_, _>>();
    if !protect_default_profile {
        let default_is_exact_takeover =
            read_optional_profile_file(&profile_config_path(&default_profile))?
                .as_deref()
                .is_some_and(|content| {
                    is_codex_local_access_config_for_api_key(content, &collection.api_key)
                })
                || read_optional_profile_file(&profile_auth_path(&default_profile))?
                    .as_deref()
                    .is_some_and(|content| {
                        is_exact_codex_local_access_auth_text(content, &collection.api_key)
                    });
        if default_is_exact_takeover {
            target_profiles.insert(default_key.clone(), default_profile.clone());
        }
    }

    let mut restored_count = 0usize;
    let mut project_state_deferred = false;
    let mut profiles_with_backups = HashSet::new();
    let mut remaining_backups = Vec::new();
    for backup in std::mem::take(&mut backups.profiles) {
        check()?;
        profiles_with_backups.insert(backup.profile_dir.clone());
        if protect_default_profile && backup.profile_dir == default_key {
            remaining_backups.push(backup);
            continue;
        }
        if !target_profiles.contains_key(&backup.profile_dir)
            || !profile_still_owned_for_collection(Path::new(&backup.profile_dir), collection)?
        {
            remaining_backups.push(backup);
            continue;
        }
        let profile = &target_profiles[&backup.profile_dir];
        let is_default = backup.profile_dir == default_key;
        // The explicit command already holds the default profile lease.
        let _lease = if prepare_projects && !is_default {
            Some(codex_account::try_acquire_profile_mutation_lease(profile, "api-service-disable")?)
        } else {
            None
        };
        if restore_profile_takeover_backup(&backup, &collection.api_key, true)? {
            if prepare_projects {
                let instance_id = if is_default {
                    crate::modules::codex_instance::CODEX_DEFAULT_INSTANCE_ID
                } else {
                    &backup.profile_dir
                };
                if let Err(error) = crate::modules::codex_session_visibility::prepare_desktop_project_state_after_switch(instance_id, profile) {
                    project_state_deferred = true;
                    logger::log_codex_api_warn(&format!(
                        "API 服务已恢复实例凭据，项目状态准备推迟: instance_id={instance_id}, error={error}"
                    ));
                }
            }
            restored_count += 1;
        } else {
            remaining_backups.push(backup);
        }
    }

    check()?;
    backups.profiles = remaining_backups;
    if restored_count > 0 {
        save_takeover_backups(&backups)?;
    }

    let mut cleaned_without_backup = 0usize;
    for (profile_key, profile_dir) in target_profiles {
        check()?;
        if profiles_with_backups.contains(&profile_key)
            || backups.profile_backup_is_uncertain(&profile_key)
        {
            continue;
        }
        if !profile_still_owned_for_collection(&profile_dir, collection)? {
            continue;
        }
        if cleanup_profile_takeover_with_confirmed_no_backup(&profile_dir, &collection.api_key, true)? {
            cleaned_without_backup += 1;
        }
    }

    if restored_count > 0 || cleaned_without_backup > 0 {
        logger::log_codex_api_info(&format!(
            "Codex API 服务停用后已恢复 Live 配置: restored_profiles={}, cleaned_without_backup={}",
            restored_count, cleaned_without_backup
        ));
    }

    Ok(project_state_deferred)
}


#[cfg(test)]
mod api_service_detach_catalog_tests {
    use super::*;

    #[test]
    fn detach_drops_only_the_managed_dynamic_catalog_url() {
        let active = r#"
model_provider = "codex_local_access"

[model_providers.codex_local_access]
base_url = "http://127.0.0.1:4714/v1"
model_catalog_url = "http://localhost:4714/v1/models"
"#;
        let detached = remove_codex_local_access_config(active).unwrap();
        let doc = detached.parse::<Document>().unwrap();
        assert!(doc["model_providers"]["codex_local_access"]
            .get("model_catalog_url")
            .is_none());

        let custom = active.replace("localhost:4714", "localhost:9933");
        let detached = remove_codex_local_access_config(&custom).unwrap();
        let doc = detached.parse::<Document>().unwrap();
        assert_eq!(
            doc["model_providers"]["codex_local_access"]["model_catalog_url"].as_str(),
            Some("http://localhost:9933/v1/models")
        );
    }

    #[test]
    fn detach_restores_the_previous_catalog_url_from_backup() {
        let active = r#"
model_provider = "codex_local_access"

[model_providers.codex_local_access]
base_url = "http://127.0.0.1:4714/v1"
model_catalog_url = "http://127.0.0.1:4714/v1/models"
"#;
        let backup = r#"
model_provider = "codex_local_access"

[model_providers.codex_local_access]
base_url = "https://relay.example.test/v1"
model_catalog_url = "https://relay.example.test/codex-models"
"#;
        let restored = restore_config_toml_from_takeover_backup(Some(active), Some(backup))
            .unwrap()
            .unwrap();
        let doc = restored.parse::<Document>().unwrap();
        assert_eq!(
            doc["model_providers"]["codex_local_access"]["model_catalog_url"].as_str(),
            Some("https://relay.example.test/codex-models")
        );
    }
}
