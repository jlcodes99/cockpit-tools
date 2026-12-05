use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;

const BIN_DIR: &str = ".local/share/cockpit-tools/bin";
const POSIX_PATH: &str = "case \":$PATH:\" in *\":$HOME/.local/share/cockpit-tools/bin:\"*) ;; *) export PATH=\"$PATH:$HOME/.local/share/cockpit-tools/bin\" ;; esac";
const FISH_PATH: &str = "fish_add_path --path --append -- $HOME/.local/share/cockpit-tools/bin";

pub(super) fn install_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join(BIN_DIR))
}

pub(super) fn is_executable(path: &Path) -> bool {
    fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

pub(super) fn quote_command(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

pub(super) fn same_path(a: &Path, b: &Path) -> bool {
    a == b
        || fs::canonicalize(a)
            .ok()
            .zip(fs::canonicalize(b).ok())
            .is_some_and(|(a, b)| a == b)
}

#[derive(Default)]
pub(super) struct ShellPath {
    path: Option<String>,
    startup: Option<(PathBuf, &'static str)>,
}

impl ShellPath {
    pub(super) fn known(&self) -> bool {
        self.path.is_some()
    }

    pub(super) fn can_add_to_path(&self) -> bool {
        self.startup.is_some()
    }

    pub(super) fn first_cli(&self) -> Option<PathBuf> {
        std::env::split_paths(self.path.as_ref()?)
            .filter(|directory| directory.is_absolute())
            .map(|directory| directory.join(super::CLI_NAME))
            .find(|candidate| is_executable(candidate))
    }

    pub(super) fn add_to_path(&self, directory: &Path) -> io::Result<()> {
        if self.path.as_ref().is_some_and(|path| {
            std::env::split_paths(path).any(|entry| same_path(&entry, directory))
        }) {
            return Ok(());
        }
        let (file, line) = self.startup.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::Unsupported, "shell PATH configuration")
        })?;
        append_path(file, line)
    }
}

pub(super) async fn read_shell_path() -> ShellPath {
    let Some(home) = dirs::home_dir() else {
        return ShellPath::default();
    };
    let shell = PathBuf::from(std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into()));
    let Some(name @ ("zsh" | "bash" | "fish")) = shell.file_name().and_then(OsStr::to_str) else {
        return ShellPath::default();
    };
    let script = if name == "fish" {
        "printf '\\nCOCKPIT_PATH=%s\\nCOCKPIT_CONFIG=%s\\n' (string join : -- $PATH) \"$XDG_CONFIG_HOME\""
    } else {
        "printf '\\nCOCKPIT_PATH=%s\\nCOCKPIT_CONFIG=%s\\n' \"$PATH\" \"${ZDOTDIR:-}\""
    };
    let output = shell_output(&shell, script, &home).await;
    let path = output
        .as_deref()
        .and_then(|value| field(value, "COCKPIT_PATH="))
        .map(str::to_owned);
    let config_home = output
        .as_deref()
        .and_then(|value| field(value, "COCKPIT_CONFIG="))
        .filter(|directory| !directory.is_empty())
        .map(PathBuf::from);
    let startup = match name {
        "zsh" => (
            config_home
                .map_or(home.clone(), |directory| home.join(directory))
                .join(".zshrc"),
            POSIX_PATH,
        ),
        "bash" => (bash_profile(&home).await, POSIX_PATH),
        "fish" => (
            config_home
                .unwrap_or_else(|| home.join(".config"))
                .join("fish/config.fish"),
            FISH_PATH,
        ),
        _ => unreachable!(),
    };
    let startup = path.is_some().then_some(startup);
    ShellPath { path, startup }
}

async fn shell_output(shell: &Path, script: &str, home: &Path) -> Option<String> {
    let mut child = tokio::process::Command::new(shell)
        .args(["-lic", script])
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?.take(128 * 1024);
    tokio::time::timeout(Duration::from_secs(3), async {
        let mut output = Vec::new();
        stdout.read_to_end(&mut output).await.ok()?;
        drop(stdout);
        child
            .wait()
            .await
            .ok()?
            .success()
            .then(|| String::from_utf8_lossy(&output).into_owned())
    })
    .await
    .ok()
    .flatten()
}

fn field<'a>(output: &'a str, prefix: &str) -> Option<&'a str> {
    output
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix(prefix))
}

async fn bash_profile(home: &Path) -> PathBuf {
    for file in [".bash_profile", ".bash_login", ".profile"] {
        let file = home.join(file);
        if tokio::fs::try_exists(&file).await.unwrap_or(false) {
            return file;
        }
    }
    home.join(".bash_profile")
}

fn append_path(profile: &Path, line: &str) -> io::Result<()> {
    if let Some(parent) = profile.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(profile)?;
    fs2::FileExt::try_lock_exclusive(&file)?;
    let mut existing = String::new();
    file.read_to_string(&mut existing)?;
    if !existing.lines().any(|old| old.trim() == line) {
        file.write_all(format!("\n# Cockpit Tools\n{line}\n").as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_one_path_entry_and_preserves_shell_configuration() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join(".zshrc");
        fs::write(&file, "export KEEP=1").unwrap();
        append_path(&file, POSIX_PATH).unwrap();
        append_path(&file, POSIX_PATH).unwrap();
        assert_eq!(
            fs::read_to_string(file).unwrap(),
            format!("export KEEP=1\n# Cockpit Tools\n{POSIX_PATH}\n")
        );
    }
}
