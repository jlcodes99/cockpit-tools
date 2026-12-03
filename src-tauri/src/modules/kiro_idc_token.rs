use reqwest::{Client, RequestBuilder};
use serde::Serialize;

#[derive(Serialize)]
#[serde(tag = "grantType")]
pub(super) enum Grant<'a> {
    #[serde(rename = "urn:ietf:params:oauth:grant-type:device_code")]
    DeviceCode {
        #[serde(rename = "deviceCode")]
        value: &'a str,
    },
    #[serde(rename = "refresh_token")]
    RefreshToken {
        #[serde(rename = "refreshToken")]
        value: &'a str,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TokenRequest<'a> {
    pub client_id: &'a str,
    pub client_secret: &'a str,
    #[serde(flatten)]
    pub grant: Grant<'a>,
}

pub(super) fn request(client: &Client, endpoint: &str, token: TokenRequest<'_>) -> RequestBuilder {
    // AWS CreateToken 使用 JSON 和 camelCase 字段，而非标准 OAuth 表单。
    client.post(endpoint).json(&token)
}
