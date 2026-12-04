use reqwest::Client;

pub(crate) fn account_proxy_builder() -> reqwest::ClientBuilder {
    let builder = Client::builder();
    match crate::modules::platform_account_proxy::proxy() {
        Some(proxy) => builder.no_proxy().proxy(proxy),
        None => builder,
    }
}
/// 创建统一配置的 HTTP 客户端
pub fn create_client(timeout_secs: u64) -> Client {
    Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .build()
        .unwrap_or_else(|_| Client::new())
}

/// 创建支持按账号覆盖代理的 HTTP 客户端；配置了独立代理时强制仅走该代理，绝不静默回退直连。
pub fn create_client_with_proxy(
    timeout_secs: u64,
    proxy_url: Option<&str>,
) -> Result<Client, String> {
    let Some(proxy_url) = proxy_url.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(create_client(timeout_secs));
    };
    let proxy = reqwest::Proxy::all(proxy_url)
        .map_err(|error| format!("账号独立代理地址无效: {}", error))?;
    Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .no_proxy()
        .proxy(proxy)
        .build()
        .map_err(|error| format!("创建代理 HTTP 客户端失败: {}", error))
}


/// Existing application-wide settings still use the inherited process environment.
pub(crate) fn platform_client_builder(platform: &str) -> Result<reqwest::ClientBuilder, String> {
    apply_platform_proxy(Client::builder(), platform)
}

pub(crate) fn apply_platform_proxy(
    builder: reqwest::ClientBuilder,
    platform: &str,
) -> Result<reqwest::ClientBuilder, String> {
    if let Some(proxy) = crate::modules::platform_account_proxy::proxy() {
        return Ok(builder.no_proxy().proxy(proxy));
    }
    let config = crate::modules::config::get_user_config();
    if config.global_proxy_platforms.is_none() && config.platform_proxy_override(platform).is_none() {
        return Ok(builder);
    }
    let Some((url, no_proxy)) = config.effective_managed_proxy(Some(platform)) else {
        return Ok(builder);
    };

    let proxy = reqwest::Proxy::all(url.trim())
        .map_err(|_| "PROXY_INVALID_URL".to_owned())?;
    let bypass = crate::modules::codex_protocol::merge_local_no_proxy(no_proxy);
    Ok(builder.proxy(proxy.no_proxy(reqwest::NoProxy::from_string(&bypass))))
}

pub(crate) fn create_platform_client_with_proxy(
    platform: &str,
    timeout_secs: u64,
    proxy_url: Option<&str>,
) -> Result<Client, String> {
    match proxy_url {
        Some(url) => create_client_with_proxy(timeout_secs, Some(url)),
        None => platform_client_builder(platform)?
            .timeout(std::time::Duration::from_secs(timeout_secs))
            .build()
            .map_err(|error| error.to_string()),
    }
}
