use reqwest::Client;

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
