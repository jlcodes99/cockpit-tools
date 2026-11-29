use reqwest::{Client, ClientBuilder};

/// Shared client defaults. Callers that need an account-level proxy resolve the exit first and
/// then build the client from this builder, so timeouts and TLS behavior stay identical.
pub fn client_builder(timeout_secs: u64) -> ClientBuilder {
    ClientBuilder::new().timeout(std::time::Duration::from_secs(timeout_secs))
}

/// 创建统一配置的 HTTP 客户端
pub fn create_client(timeout_secs: u64) -> Client {
    client_builder(timeout_secs)
        .build()
        .unwrap_or_else(|_| Client::new())
}
