//! Windows default desktop only. Never infer a desktop sidecar from the wakeup CLI.
use std::path::{Path, PathBuf};
use std::process::Command;

const OVERRIDE: &str = "COCKPIT_CODEX_DESKTOP_CLI_PATH";

pub(super) fn configured() -> Option<PathBuf> {
    let raw = std::env::var_os(OVERRIDE)?;
    if raw.is_empty() {
        return None;
    }
    let cli = validate(Path::new(&raw));
    if cli.is_none() {
        crate::modules::logger::log_warn(
            "[Codex Start] Ignoring invalid COCKPIT_CODEX_DESKTOP_CLI_PATH; using desktop default",
        );
    }
    cli
}

pub(super) fn validate(path: &Path) -> Option<PathBuf> {
    // Reject drive-relative paths, UNC/device names, arguments and alternate data streams
    // before opening the file. Recheck the target in case it's a link or junction.
    let roots = super::windows_fixed_drive_roots();
    let local_exe = |p: &Path| {
        roots.iter().any(|root| p.starts_with(root))
            && p.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            && p.to_str().is_some_and(|s| s.matches(':').count() == 1)
    };
    if !local_exe(path) {
        return None;
    }
    let canonical = path.canonicalize().ok()?;
    let target = PathBuf::from(super::normalize_windows_user_facing_path(
        canonical.to_str()?,
    ));
    (local_exe(&target) && target.is_file()).then_some(target)
}

pub(super) fn apply(command: &mut Command, path: Option<&Path>) {
    // Clear inherited and generic environment values even when no override was selected.
    command.env_remove(OVERRIDE).env_remove("CODEX_CLI_PATH");
    if let Some(path) = path {
        command.env("CODEX_CLI_PATH", path);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        codex_default_store_shell_command, codex_package_launch_request,
        codex_package_launcher::{LaunchRequest, PendingReceipt},
        prepare_codex_windows_default_command, CodexRegisteredLaunch,
    };
    use super::*;

    fn package() -> CodexRegisteredLaunch {
        CodexRegisteredLaunch {
            family_name: "TestFamily".into(),
            app_id: "App".into(),
            executable: r"C:\Program Files\Example\ChatGPT.exe".into(),
        }
    }

    fn env(cmd: &Command, key: &str) -> Option<String> {
        cmd.get_envs()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .expect("the launch must set or explicitly remove this key")
            .1
            .map(|v| v.to_str().unwrap().to_owned())
    }

    #[test]
    fn validates_local_files_not_commands_or_directories() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("本机 CLI.EXE");
        std::fs::write(&exe, b"fixture").unwrap();
        assert_eq!(
            validate(&exe).unwrap().canonicalize().unwrap(),
            exe.canonicalize().unwrap()
        );
        for bad in [
            "codex.exe",
            r"X:codex.exe",
            r"\\server\share\codex.exe",
            r"\\?\C:\cli.exe",
            r"C:\bin\cli.exe:stream.exe",
            r"C:\bin\cli.cmd",
            r"C:\bin\cli.exe --debug",
        ] {
            assert!(validate(Path::new(bad)).is_none());
        }
        std::fs::remove_file(&exe).unwrap();
        assert!(validate(&exe).is_none());
        std::fs::create_dir(&exe).unwrap();
        assert!(validate(&exe).is_none());
    }

    #[test]
    fn ordinary_launch_clears_inherited_cli_and_preserves_home_and_arguments() {
        let mut command = Command::new("ChatGPT.exe");
        command
            .env("CODEX_CLI_PATH", "stale.exe")
            .env(OVERRIDE, "other.exe");
        prepare_codex_windows_default_command(&mut command, &[], None, None);
        assert_eq!(env(&command, "CODEX_CLI_PATH"), None);
        assert_eq!(env(&command, OVERRIDE), None);
        let cli = r"C:\Trusted tools\codex.exe";
        prepare_codex_windows_default_command(
            &mut command,
            &["--example".into()],
            Some("custom"),
            Some(Path::new(cli)),
        );
        assert_eq!(env(&command, "CODEX_CLI_PATH").as_deref(), Some(cli));
        assert_eq!(env(&command, "CODEX_HOME").as_deref(), Some("custom"));
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["--example"]);
    }

    #[test]
    fn package_transport_preserves_explicit_default_override_only() {
        let receipt = PendingReceipt::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Trusted CLI.exe");
        std::fs::write(&path, b"fixture").unwrap();
        let target = validate(&path).unwrap();
        let cli = target.to_str().unwrap();
        for (user_data, selected, expected) in [
            (None, None, None),
            (None, Some(Path::new(cli)), Some(cli)),
            (Some(Path::new("managed")), Some(Path::new(cli)), None),
        ] {
            let request = codex_package_launch_request(
                &package(),
                Some("custom"),
                user_data,
                &[],
                &[("CODEX_CLI_PATH".into(), "stale.exe".into())],
                selected,
                &receipt,
            );
            let bytes = serde_json::to_vec(&request).unwrap();
            let restored: LaunchRequest = serde_json::from_slice(&bytes).unwrap();
            let command = restored.child_command();
            assert_eq!(env(&command, "CODEX_CLI_PATH").as_deref(), expected);
            assert_eq!(env(&command, "CODEX_HOME").as_deref(), Some("custom"));
            assert_eq!(env(&command, OVERRIDE), None);
        }
        let request =
            codex_package_launch_request(&package(), None, None, &[], &[], Some(&target), &receipt);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(env(&request.child_command(), "CODEX_CLI_PATH"), None);
    }

    #[test]
    fn store_activation_skips_explorer_when_a_child_environment_is_needed() {
        let shell = |overrides, cli| {
            codex_default_store_shell_command(
                Path::new(r"C:\Windows"),
                &package(),
                None,
                &[],
                overrides,
                cli,
            )
        };
        assert!(shell(false, None).is_some());
        assert!(shell(true, None).is_none());
        assert!(shell(false, Some(Path::new(r"C:\tools\codex.exe"))).is_none());
    }
}
