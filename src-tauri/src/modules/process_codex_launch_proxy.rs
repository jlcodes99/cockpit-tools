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

    // Only Windows desktop child processes need this override. Node rejects
    // the managed HTTP_PROXY=socks5h://... before the client can initialize.
    #[cfg(any(windows, test))]
    fn windows_desktop_env(&self) -> Vec<(&'static str, String)> {
        let mut pairs = self.env_overrides();
        if matches!(self, Self::Managed(_)) {
            pairs.push(("NODE_USE_ENV_PROXY", "0".into()));
        }
        pairs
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
            Self::Managed(port) => proxy_env_with_direct_hosts(
                managed_desktop_proxy_env_pairs(*port),
                &config::get_codex_proxy_direct_hosts(),
            ),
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
fn regression_managed_windows_proxy_does_not_change_dotenv_or_direct_mode() {
    let proxy = CodexLaunchProxy::Managed(17241);
    let env = proxy.windows_desktop_env();
    assert!(env.contains(&("NODE_USE_ENV_PROXY", "0".into())));
    assert!(env.contains(&("HTTP_PROXY", "socks5h://127.0.0.1:17241".into())));
    assert!(env.contains(&("HTTPS_PROXY", "http://127.0.0.1:17241".into())));
    for other in [proxy.dotenv_overrides().unwrap(), CodexLaunchProxy::Direct.windows_desktop_env(),
        CodexLaunchProxy::ClientDefaults.windows_desktop_env()] {
        assert!(!other.iter().any(|(key, _)| *key == "NODE_USE_ENV_PROXY"));
    }
}
