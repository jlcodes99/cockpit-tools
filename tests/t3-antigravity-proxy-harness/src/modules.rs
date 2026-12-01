pub mod antigravity_proxy {
    pub async fn has_managed_binding(account: &str) -> Result<bool, String> {
        crate::access(|m| {
            if m.resolver_fails {
                Err("mock resolver failed".into())
            } else {
                Ok(m.managed.contains(account))
            }
        })
    }
    pub fn route_id(account: &str) -> String {
        format!("mock-antigravity:{account}")
    }
}
pub mod codex_proxy_desktop_router {
    pub async fn ensure_account_entry(route: &str) -> Result<String, String> {
        crate::event(crate::Event::Resolve(route.to_owned()));
        crate::access(|m| {
            if m.listener_fails || m.listener_fail_routes.contains(route) {
                return Err("mock listener failed".into());
            }
            Ok(m.endpoint
                .get(route)
                .cloned()
                .unwrap_or_else(|| "socks5h://127.0.0.1:41000".into()))
        })
    }
}
pub mod process {
    pub fn antigravity_launch_proxy_pairs(url: Option<&str>) -> Vec<(&'static str, String)> {
        crate::event(crate::Event::Pairs);
        let Some(url) = url else {
            panic!("production module must not request global defaults")
        };
        // Exact canonical LOCAL_PROXY_BYPASS_HOSTS order from the real
        // codex_protocol.rs/account_proxy_env_pairs, including both CIDRs.
        let bypass = "127.0.0.1,127.0.0.0/8,localhost,::1,::1/128";
        [
            "http_proxy",
            "https_proxy",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "all_proxy",
            "ALL_PROXY",
        ]
        .into_iter()
        .map(|key| (key, url.to_owned()))
        .chain([
            ("no_proxy", bypass.to_owned()),
            ("NO_PROXY", bypass.to_owned()),
        ])
        .collect()
    }
}
pub mod secure_account_storage {
    use serde::{de::DeserializeOwned, Serialize};
    pub fn serialize_account_file<T: Serialize>(
        context: &str,
        value: &T,
    ) -> Result<String, String> {
        assert_eq!(context, "t3-antigravity-proxy-environment");
        crate::event(crate::Event::Seal);
        crate::access(|m| {
            if m.seal_fails {
                return Err("mock sealing failed".into());
            }
            m.seal_count += 1;
            let opaque = format!("mock-opaque-sealed-{}", m.seal_count);
            m.sealed.insert(
                opaque.clone(),
                serde_json::to_value(value).map_err(|_| "mock encode")?,
            );
            Ok(opaque)
        })
    }
    pub fn deserialize_encrypted_snapshot<T: DeserializeOwned>(sealed: &str) -> Result<T, String> {
        crate::event(crate::Event::Open);
        let value =
            crate::access(|m| m.sealed.get(sealed).cloned()).ok_or("mock unknown sealed state")?;
        serde_json::from_value(value).map_err(|_| "mock invalid sealed state".into())
    }
}
pub mod logger {
    pub fn log_warn(_: &str) {
        crate::event(crate::Event::Warning);
    }
}
#[path = "parent.rs"]
pub mod t3code_provider_bindings;
