//! Source-scoped DNS and IPv6 settings for Mihomo.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::IpAddr;

const DEFAULT_DNS_SERVER: &str = "https://1.1.1.1/dns-query";

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct NetworkOptions {
    pub doh: bool,
    #[serde(rename = "dnsServers", skip_serializing_if = "Vec::is_empty")]
    pub dns_servers: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ipv6: Option<bool>,
    /// Read old source and account snapshots, but never persist or apply interface binding.
    #[serde(skip_serializing)]
    pub interface: String,
}
impl NetworkOptions {
    pub fn validate(&self) -> Result<(), String> {
        let n = &self.interface;
        if n.len() > 128
            || n.chars()
                .any(|c| c.is_control() || ['/', '\\', '"', '\''].contains(&c))
            || n.trim() != n
        {
            return Err("PROXY_NETWORK_INVALID".into());
        }
        if self
            .dns_servers
            .iter()
            .any(|server| !valid_dns_server(server))
        {
            return Err("PROXY_DNS_INVALID".into());
        }
        Ok(())
    }
    pub fn apply(&self, config: &mut Value) -> Result<(), String> {
        self.validate()?;
        if self.doh {
            // No listener, fake-IP, route hijacking or system DNS changes.
            let servers: Vec<&str> = if self.dns_servers.is_empty() {
                vec![DEFAULT_DNS_SERVER]
            } else {
                self.dns_servers.iter().map(String::as_str).collect()
            };
            config["dns"] = json!({"enable":true,"ipv6":self.ipv6.unwrap_or_else(|| ipv6_default(config)),
                "enhanced-mode":"redir-host","respect-rules":false,
                "default-nameserver":["system"],
                "nameserver":servers,
                "proxy-server-nameserver":servers,
                "fallback":[],"fallback-filter":{"geoip":false}});
        }
        if let Some(ipv6) = self.ipv6 {
            config["ipv6"] = json!(ipv6);
            if let Some(dns) = config.get_mut("dns").and_then(Value::as_object_mut) {
                dns.insert("ipv6".into(), json!(ipv6));
            }
        }
        Ok(())
    }
}

pub fn ipv6_default(config: &Value) -> bool {
    // Mihomo defaults its top-level IPv6 setting to true.
    config["ipv6"].as_bool().unwrap_or(true)
}

fn valid_dns_server(server: &str) -> bool {
    if server
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control() || ch == '\\')
    {
        return false;
    }
    if server == "system" || server.parse::<IpAddr>().is_ok() {
        return true;
    }
    let url = if let Some((_, address)) = server.split_once("://") {
        if address.starts_with('/') {
            return false;
        }
        url::Url::parse(server)
    } else {
        url::Url::parse(&format!("udp://{server}"))
    };
    url.is_ok_and(|url| {
        matches!(
            url.scheme(),
            "udp" | "tcp" | "tls" | "http" | "https" | "quic"
        ) && url.host_str().is_some_and(|host| !host.is_empty())
            && url.port() != Some(0)
            && url.username().is_empty()
            && url.password().is_none()
            && (matches!(url.scheme(), "http" | "https") || url.path().is_empty())
    })
}
