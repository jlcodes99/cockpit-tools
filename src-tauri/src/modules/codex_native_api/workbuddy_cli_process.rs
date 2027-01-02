//! Official Node CLI. The workspace is private per thread, the login belongs
//! to the configured CLI home, and all local actions go back to Codex.
//! Hosted search follows the client's explicit, unfiltered web capability.
use super::super::workbuddy_cli::Binding;
use super::{error, normalize_path, LaunchConfig, PreparedProcess, ServiceError, SessionFiles};
use serde_json::json;
use std::{path::Path, process::Stdio};
use tokio::process::Command;

pub(super) fn prepare(
    config: &LaunchConfig,
    binding: &Binding,
    files: Option<&SessionFiles>,
    web: bool,
) -> Result<PreparedProcess, ServiceError> {
    super::super::workbuddy_cli::check_launch(binding)?;
    if !config.access_token.is_empty()
        || config.antigravity_source.is_some()
        || config.source_generation != binding.generation
        || !config.domestic
    {
        return Err(super::super::workbuddy_cli::source_changed());
    }
    let unavailable = |_| {
        error(
            503,
            "workbuddy_cli_workspace_failed",
            "Could not prepare the independent CodeBuddy CLI workspace",
        )
    };
    let (root, profile) = if let Some(files) = files {
        let root = files.profile_root(&config.account_id);
        std::fs::create_dir_all(&root).map_err(unavailable)?;
        crate::modules::t3code_provider_bindings::restrict_dir(&files.dir);
        (root, None)
    } else {
        let slot = tempfile::Builder::new()
            .prefix("cockpit-workbuddy-delegate-")
            .tempdir()
            .map_err(unavailable)?;
        (slot.path().to_owned(), Some(slot))
    };
    let root = normalize_path(root.canonicalize().map_err(unavailable)?);
    let workspace = root.join("workspace");
    let temp = root.join("tmp");
    std::fs::create_dir_all(&workspace).map_err(unavailable)?;
    std::fs::create_dir_all(&temp).map_err(unavailable)?;
    let mut command = command(
        binding,
        &workspace,
        &temp,
        &config.model,
        &config.effort,
        web,
        profile.is_none(),
    );
    crate::modules::process::apply_platform_proxy_env_to_command(command.as_std_mut(), "workbuddy");
    Ok(PreparedProcess {
        profile,
        workspace,
        command,
        #[cfg(test)]
        cli_path: binding.entry.clone(),
        credentials: None,
        metadata_slot: None,
        mcp: None,
    })
}

pub(super) fn command(
    binding: &Binding,
    workspace: &Path,
    temp: &Path,
    model: &str,
    effort: &str,
    web: bool,
    persist: bool,
) -> Command {
    let home = &binding.home;
    // Do not enable native filesystem or terminal commands. Even when a
    // client grants full access, its tool boundary must not move to our host.
    let tools = if web {
        "DelegateTool,WebSearch"
    } else {
        "DelegateTool"
    };
    let settings = json!({
        "autoUpdates":false, "daemon":{"preventSleep":false},
        "autoCompactEnabled":false, "promptSuggestionEnabled":false,
        "fileCheckpointingEnabled":false, "enabledPlugins":{}, "hooks":{},
        "enableAllProjectMcpServers":false,"disableWorkflows":true,
        "memory":{"enabled":false,"autoMemoryEnabled":false,"parentDiscovery":false}
    });
    let mut cmd = Command::new(&binding.node);
    cmd.env_clear()
        .env("HOME",home).env("USERPROFILE",home)
        .env("APPDATA",home.join("AppData/Roaming")).env("LOCALAPPDATA",home.join("AppData/Local"))
        .env("CODEBUDDY_CONFIG_DIR", home.join(".codebuddy"))
        .env("XDG_CONFIG_HOME",home.join(".config")).env("XDG_CACHE_HOME",home.join(".cache"))
        .env("XDG_DATA_HOME",home.join(".local/share"))
        .env("TMPDIR",temp).env("TMP",temp).env("TEMP",temp)
        .env("CODEBUDDY_INTERNET_ENVIRONMENT","internal")
        .env("CODEBUDDY_PLUGIN_BACKGROUND_MANAGEMENT","0")
        .env("CODEBUDDY_DISABLE_PLUGIN_INSTALLS","1")
        .env("CODEBUDDY_DISABLE_EXTENDED_PLUGIN_HOOKS","1")
        .env("CODEBUDDY_CODE_DISABLE_BACKGROUND_TASKS","1")
        .env("CODEBUDDY_DISABLE_BUILTIN_SUBAGENTS","1")
        .env("CODEBUDDY_DISABLE_AUTO_MEMORY","1").env("CODEBUDDY_DISABLE_PARENT_MEMORY","1")
        .env("CODEBUDDY_DISABLE_CRON","1").env("CODEBUDDY_DISABLE_WORKFLOWS","1")
        .env("CODEBUDDY_CODE_DISABLE_TERMINAL_TITLE","1")
        .env("CODEBUDDY_CODE_DISABLE_SESSION_SUMMARY","1")
        .env("CODEBUDDY_DISABLE_FILE_LOGS","1").env("CODEBUDDY_DISABLE_TRACE_COLLECTOR","1")
        .env("CODEBUDDY_CODE_DISABLE_FILE_CHECKPOINTING","1")
        .env("CODEBUDDY_DISABLE_SESSION_HISTORY_CLEANUP","1")
        .env("CODEBUDDY_MAX_RETRIES","0").env("CODEBUDDY_MODEL_401_MAX_RETRIES","0")
        .env("CODEBUDDY_RETRY_WATCHDOG","0").env("DISABLE_AUTOUPDATER","1")
        .env("DISABLE_TELEMETRY","true").env("DO_NOT_TRACK","1")
        .arg(&binding.entry)
        .args(["--acp","--acp-transport","stdio","--tools",tools,"--allowedTools",tools,
               "--permission-mode","dontAsk","--strict-mcp-config","--setting-sources","none",
               "--settings"]).arg(settings.to_string())
        .args(["--system-prompt","Use the tools registered by Codex for local actions. Never execute operations outside the client or retry a denied action."])
        .current_dir(workspace)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    if !persist {
        cmd.arg("--no-session-persistence");
    }
    if !model.is_empty() {
        cmd.arg("--model").arg(model);
    }
    if !effort.is_empty() {
        cmd.arg("--effort").arg(effort);
    }
    #[cfg(windows)]
    {
        // With a deep per-thread TEMP, Node 24.12 can spin in
        // enableCompileCache() before the CLI reads the first ACP frame.
        // Keep isolated scratch paths; opt out only for this CLI process.
        cmd.env("CODEBUDDY_DISABLE_COMPILE_CACHE", "1");
        for key in ["SystemRoot", "WINDIR", "COMSPEC", "PATHEXT"] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        let mut paths = vec![binding.node.parent().unwrap_or(home).to_path_buf()];
        if let Some(win) = std::env::var_os("SystemRoot") {
            paths.push(Path::new(&win).join("System32"));
        }
        if let Ok(path) = std::env::join_paths(paths) {
            cmd.env("PATH", path);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.as_std_mut().process_group(0);
        cmd.env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standalone_cli_uses_an_explicit_config_and_client_tools_only() {
        let mut binding = Binding::fixture("workbuddy-oauth:example");
        let root = tempfile::tempdir().unwrap();
        let cli = std::sync::Arc::get_mut(&mut binding).unwrap();
        cli.node = root.path().join("node");
        cli.entry = root.path().join("bin/codebuddy");
        cli.home = root.path().join("login");
        let workspace = root.path().join("empty");
        let temp = root.path().join("temp");
        let cmd = command(
            cli,
            &workspace,
            &temp,
            "deepseek-v4.1-flash",
            "low",
            false,
            true,
        );
        let native = cmd.as_std();
        assert_eq!(native.get_current_dir(), Some(workspace.as_path()));
        let values: std::collections::HashMap<_, _> = native
            .get_envs()
            .map(|(k, v)| (k.to_string_lossy().to_string(), v))
            .collect();
        for key in [
            "CODEBUDDY_AUTH_TOKEN",
            "CODEBUDDY_API_KEY",
            "CODEBUDDY_HOST",
            "NODE_OPTIONS",
            "WORKBUDDY_CONFIG_DIR",
        ] {
            assert!(!values.contains_key(key));
        }
        assert_eq!(
            values["CODEBUDDY_CONFIG_DIR"],
            Some(cli.home.join(".codebuddy").as_os_str())
        );
        #[cfg(windows)]
        assert_eq!(
            values["CODEBUDDY_DISABLE_COMPILE_CACHE"],
            Some(std::ffi::OsStr::new("1"))
        );
        assert_eq!(values["TMP"], Some(temp.as_os_str()));
        let args = native
            .get_args()
            .map(|s| s.to_string_lossy().to_string())
            .collect::<Vec<_>>();
        assert!(args.windows(2).any(|p| p == ["--tools", "DelegateTool"]));
        assert!(!args.iter().any(|arg| arg.contains("WebSearch")));
        let with_web = command(cli, &workspace, &temp, "fixture", "low", true, false);
        assert!(with_web
            .as_std()
            .get_args()
            .any(|v| v == "DelegateTool,WebSearch"));
        assert!(args
            .windows(2)
            .any(|p| p == ["--model", "deepseek-v4.1-flash"]));
        assert!(!args.iter().any(|s| matches!(
            s.as_str(),
            "--serve" | "--no-session-persistence" | "bypassPermissions"
        )));
    }
}
