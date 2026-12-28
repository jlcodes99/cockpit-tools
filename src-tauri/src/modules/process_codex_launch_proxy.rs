/// Keep an explicit direct choice distinct from inheriting the client's defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodexLaunchProxy {
    Inherit,
    Direct,
    Managed(u16),
    ClientDefaults,
}

impl CodexLaunchProxy {
    pub fn append_electron_args(&self, args: &mut Vec<String>) {
        match self {
            Self::ClientDefaults => (),
            Self::Inherit => append_global_electron_proxy_args(args),
            Self::Direct => {
                clear_electron_proxy_args(args);
                args.push("--no-proxy-server".into());
            }
            Self::Managed(port) => append_managed_desktop_proxy_args(
                args, *port, &config::get_codex_proxy_direct_hosts(),
            ),
        }
    }

    #[cfg(windows)]
    fn prepare_windows_cua(&self, home: &std::path::Path, env: &[(&str, String)]) {
        // ClientDefaults inherits the parent environment, but must not persist it in the plugin.
        let pairs = if matches!(self, Self::ClientDefaults | Self::Direct) { &[][..] } else { env };
        crate::codex_cua_proxy::prepare(Some(home), pairs, matches!(self, Self::Inherit));
    }

    // Windows desktop children need HTTP proxy URLs for Node's environment
    // proxy support. The managed loopback endpoint also accepts HTTP CONNECT.
    // Node rejects HTTP_PROXY=socks5h://... during startup, so leaving SOCKS
    // URLs in place forced the whole process tree to disable env proxying and
    // made ChatGPT's Node app-server connect directly for workspace routing.
    #[cfg(any(windows, test))]
    fn windows_desktop_env(&self) -> Vec<(&'static str, String)> {
        if let Self::Managed(port) = self {
            let direct_hosts = config::get_codex_proxy_direct_hosts();
            let mut pairs = proxy_env_with_direct_hosts(
                managed_windows_desktop_proxy_env_pairs(*port),
                &direct_hosts,
            );
            pairs.push(("NODE_USE_ENV_PROXY", "1".into()));
            return pairs;
        }
        self.env_overrides()
    }

    pub(crate) fn dotenv_overrides(&self) -> Result<Vec<(&'static str, String)>, String> {
        if matches!(self, Self::Managed(0)) { return Err("PROXY_ENV_STORAGE".into()); }
        if matches!(self, Self::Inherit | Self::ClientDefaults) { return Ok(Vec::new()); }
        Ok(self.env_overrides())
    }

    // Explicit empty overrides also work across LaunchServices and the Windows
    // package helper, whose child can inherit an environment different from ours.
    pub(crate) fn env_overrides(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Inherit => {
                let direct_hosts = config::get_codex_proxy_direct_hosts();
                let pairs = managed_proxy_env_pairs_for_platform(Some("codex"), !direct_hosts.is_empty());
                proxy_env_with_direct_hosts(pairs, &direct_hosts)
            }
            Self::ClientDefaults => ["http_proxy", "https_proxy", "all_proxy", "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "no_proxy", "NO_PROXY"]
                .into_iter().map(|key| (key, std::env::var(key).unwrap_or_default())).collect(),
            Self::Managed(port) => {
                let direct_hosts = config::get_codex_proxy_direct_hosts();
                #[cfg(windows)]
                let base = managed_windows_desktop_proxy_env_pairs(*port);
                #[cfg(not(windows))]
                let base = managed_desktop_proxy_env_pairs(*port);
                proxy_env_with_direct_hosts(base, &direct_hosts)
            }
            Self::Direct => [
                ("http_proxy", ""),
                ("https_proxy", ""),
                ("all_proxy", ""),
                ("HTTP_PROXY", ""),
                ("HTTPS_PROXY", ""),
                ("ALL_PROXY", ""),
                ("no_proxy", "*"),
                ("NO_PROXY", "*"),
            ]
            .into_iter()
            .map(|(key, value)| (key, value.to_owned()))
            .collect(),
        }
    }
}

fn managed_windows_desktop_proxy_env_pairs(port: u16) -> Vec<(&'static str, String)> {
    // The local managed listener supports SOCKS5 and HTTP CONNECT on the same
    // port. Node's NODE_USE_ENV_PROXY only accepts http(s):// proxy URLs, and
    // its WebSocket transport checks that variable before using proxyEnv.
    account_proxy_env_pairs(&format!("http://127.0.0.1:{port}"))
}

fn proxy_env_with_direct_hosts(
    mut pairs: Vec<(&'static str, String)>,
    direct_hosts: &[String],
) -> Vec<(&'static str, String)> {
    if direct_hosts.is_empty() {
        return pairs;
    }
    let existing = pairs
        .iter()
        .find_map(|(key, value)| (*key == "no_proxy").then_some(value.as_str()))
        .unwrap_or("");
    let merged = crate::modules::codex_protocol::merge_local_no_proxy(&format!(
        "{existing},{}",
        direct_hosts.join(",")
    ));
    pairs.retain(|(key, _)| !key.eq_ignore_ascii_case("no_proxy"));
    pairs.extend([("no_proxy", merged.clone()), ("NO_PROXY", merged)]);
    pairs
}

pub(crate) fn proxy_environment_for_check(proxy: &CodexLaunchProxy) -> std::collections::BTreeMap<String, String> {
    let mut result = std::collections::BTreeMap::new();
    for key in ["http_proxy", "https_proxy", "all_proxy", "no_proxy"] {
        if let Ok(value) = std::env::var(key).or_else(|_| std::env::var(key.to_ascii_uppercase())) {
            result.insert(key.to_owned(), value);
        }
    }
    let mut command = Command::new("never-launched-proxy-check");
    apply_effective_proxy_env_to_command(&mut command, proxy);
    for (key, value) in command.get_envs() {
        result.insert(key.to_string_lossy().to_ascii_lowercase(), value.map(|v| v.to_string_lossy().into_owned()).unwrap_or_default());
    }
    result
}

#[test]
fn regression_managed_windows_proxy_keeps_node_env_proxy_enabled_with_http_connect_urls() {
    let proxy = CodexLaunchProxy::Managed(17241);
    let env = proxy.windows_desktop_env();
    for key in [
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
    ] {
        let value = env
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.as_str());
        assert_eq!(value, Some("http://127.0.0.1:17241"), "{key}");
    }
    assert!(env.contains(&("NODE_USE_ENV_PROXY", "1".into())));
    assert!(!env
        .iter()
        .any(|(_, value)| value.starts_with("socks")));
    for other in [proxy.dotenv_overrides().unwrap(), CodexLaunchProxy::Direct.windows_desktop_env(),
        CodexLaunchProxy::ClientDefaults.windows_desktop_env()] {
        assert!(!other.iter().any(|(key, _)| *key == "NODE_USE_ENV_PROXY"));
    }
    #[cfg(windows)]
    for key in ["http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] {
        let value = proxy
            .dotenv_overrides()
            .unwrap()
            .into_iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value);
        assert_eq!(value.as_deref(), Some("http://127.0.0.1:17241"), "{key}");
    }
}

#[test]
fn managed_windows_desktop_proxy_urls_are_node_compatible_http_connect() {
    let pairs = managed_windows_desktop_proxy_env_pairs(17241);
    for key in [
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
    ] {
        let value = pairs
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.as_str());
        assert_eq!(value, Some("http://127.0.0.1:17241"), "{key}");
        let parsed = url::Url::parse(value.unwrap()).unwrap();
        assert_eq!(parsed.scheme(), "http");
        assert_eq!(parsed.host_str(), Some("127.0.0.1"));
        assert_eq!(parsed.port(), Some(17241));
    }
    assert!(pairs
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("no_proxy"))
        .all(|(_, value)| value.contains("127.0.0.1") && value.contains("localhost")));
}
