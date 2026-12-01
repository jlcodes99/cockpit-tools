use std::{
    fs::{self, File},
    io::{self, Read},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
};

use crate::models::Account;

const FILE_STORAGE_ENV: &str = "AGY_CLI_FORCE_FILE_TOKEN_STORAGE";
const WINDOWS_REPARSE_POINT: u32 = 0x400;

pub(crate) struct IsolatedDesktop {
    home: PathBuf,
}

pub(crate) fn instance_gemini_dir(instance_id: &str) -> Result<Option<PathBuf>, String> {
    let home = instance_home(instance_id)?;
    let gemini = home.join(".gemini");
    for path in [home.parent().expect("instance home parent"), &home, &gemini] {
        match fs::symlink_metadata(path) {
            Ok(metadata)
                if metadata.is_dir() && metadata.file_attributes() & WINDOWS_REPARSE_POINT == 0 => {
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            _ => return Err("无法读取 Antigravity 独立登录目录".into()),
        }
    }
    Ok(Some(gemini))
}

pub(crate) fn read_instance_credential(
    instance_id: &str,
) -> Result<Option<super::antigravity_credential::AntigravitySystemCredential>, String> {
    let Some(gemini) = instance_gemini_dir(instance_id)? else {
        return Ok(None);
    };
    super::antigravity_credential::read_antigravity_credential_file(
        &gemini.join(super::antigravity_credential::DESKTOP_FALLBACK_FILE),
    )
}

impl IsolatedDesktop {
    pub(crate) fn prepare(
        executable: &Path,
        instance_id: &str,
        profile: &Path,
        other_profiles: impl IntoIterator<Item = PathBuf>,
    ) -> Result<Self, String> {
        let profile = canonical_profile(profile)?;
        for other in other_profiles {
            let other = match other.canonicalize() {
                Ok(path) => path,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(format!("无法检查其他 Antigravity 实例目录: {error}")),
            };
            if profile.starts_with(&other) || other.starts_with(&profile) {
                return Err("Antigravity 独立实例目录不能与其他实例目录重叠".into());
            }
        }

        let server = executable
            .with_file_name("resources")
            .join("bin")
            .join("language_server.exe");
        let supported = File::open(&server)
            .and_then(|file| supports_file_storage(file))
            .unwrap_or(false);
        if !supported {
            return Err("此 Antigravity 版本不支持独立登录存储，请更新 Antigravity 后重试".into());
        }

        let home = instance_home(instance_id)?;
        for path in [
            home.parent().expect("instance home parent"),
            &home,
            &home.join(".gemini"),
        ] {
            ensure_directory(path)?;
        }
        Ok(Self { home })
    }

    pub(crate) fn write_account(&self, account: &Account) -> Result<(), String> {
        super::antigravity_credential::write_antigravity_instance_credential(
            &self.home.join(".gemini"),
            account,
        )
    }

    pub(crate) fn configure(&self, command: &mut Command) {
        // The Electron main process resolves .gemini through os.homedir();
        // the bundled language server inherits this home and file-storage mode.
        command
            .env("USERPROFILE", &self.home)
            .env(FILE_STORAGE_ENV, "1")
            .env_remove("ANTIGRAVITY_GEMINI_DIR")
            .env_remove("ANTIGRAVITY_APP_DATA_DIR")
            .env_remove("JETSKI_OAUTH_TOKEN");
    }
}

fn canonical_profile(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() || !path.is_dir() {
        return Err("Antigravity 独立实例需要已存在的绝对目录".into());
    }
    path.canonicalize()
        .map_err(|error| format!("无法检查 Antigravity 实例目录: {error}"))
}

pub(crate) fn validate_profile_arguments(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| {
        arg.split('=')
            .next()
            .and_then(|flag| {
                flag.strip_prefix("--")
                    .or_else(|| flag.strip_prefix(['-', '/']))
            })
            .is_some_and(|flag| flag.eq_ignore_ascii_case("user-data-dir"))
    }) {
        return Err("Antigravity 独立实例的自定义参数不能覆盖 --user-data-dir".into());
    }
    Ok(())
}

fn instance_home(instance_id: &str) -> Result<PathBuf, String> {
    let id = uuid::Uuid::parse_str(instance_id).map_err(|_| "Antigravity 实例 ID 无效")?;
    let local = dirs::data_local_dir().ok_or("无法定位 Windows 用户的本地应用数据目录")?;
    Ok(local.join("CockpitTools-Antigravity").join(id.to_string()))
}

fn ensure_directory(path: &Path) -> Result<(), String> {
    match fs::create_dir(path) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
        Err(err) => return Err(format!("创建 Antigravity 独立实例目录失败: {err}")),
    }
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("无法检查 Antigravity 独立实例目录: {error}"))?;
    if !metadata.is_dir() || metadata.file_attributes() & WINDOWS_REPARSE_POINT != 0 {
        return Err("Antigravity 独立登录目录不能是链接或重解析点".into());
    }
    Ok(())
}

fn supports_file_storage(mut reader: impl Read) -> io::Result<bool> {
    let marker = FILE_STORAGE_ENV.as_bytes();
    let mut buffer = [0; 64 * 1024];
    let mut retained = 0;
    loop {
        let bytes_read = reader.read(&mut buffer[retained..])?;
        if bytes_read == 0 {
            return Ok(false);
        }
        let end = retained + bytes_read;
        if buffer[..end]
            .windows(marker.len())
            .any(|window| window == marker)
        {
            return Ok(true);
        }
        retained = end.min(marker.len() - 1);
        buffer.copy_within(end - retained..end, 0);
    }
}

pub(crate) fn delete_home(instance_id: &str) -> Result<(), String> {
    let home = instance_home(instance_id)?;
    for path in [home.parent().expect("instance home parent"), &home] {
        match fs::symlink_metadata(path) {
            Ok(metadata)
                if metadata.is_dir() && metadata.file_attributes() & WINDOWS_REPARSE_POINT == 0 => {
            }
            Ok(_) => return Err("Antigravity 独立登录目录不能是链接或重解析点".into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(format!("无法检查 Antigravity 独立实例目录: {error}")),
        }
    }
    trash::delete(&home)
        .map_err(|error| format!("移动 Antigravity 实例登录目录到回收站失败: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_storage_requires_the_explicit_runtime_setting() {
        assert!(!supports_file_storage(&b"SSH_CONNECTION"[..]).unwrap());
        let mut bytes = vec![0; 64 * 1024 - 10];
        bytes.extend_from_slice(FILE_STORAGE_ENV.as_bytes());
        assert!(supports_file_storage(&bytes[..]).unwrap());
    }

    #[test]
    fn profile_arguments_cannot_redirect_the_child_to_another_instance() {
        for flag in [
            "--user-data-dir",
            "--USER-DATA-DIR=C:\\Other",
            "-user-data-dir",
            "/user-data-dir",
        ] {
            assert!(validate_profile_arguments(&[flag.into()]).is_err());
        }
        assert!(validate_profile_arguments(&["--".into(), "--user-data-dir".into()]).is_err());
        assert!(validate_profile_arguments(&["--".into(), "C:\\Project".into()]).is_ok());
    }

    #[test]
    fn a_named_instance_cannot_use_the_default_instances_directory() {
        let root = tempfile::tempdir().unwrap();
        let child = root.path().join("child");
        fs::create_dir(&child).unwrap();
        let result = IsolatedDesktop::prepare(
            &root.path().join("Antigravity.exe"),
            "unused",
            &child,
            [root.path().to_path_buf()],
        );
        assert!(matches!(result, Err(error) if error.contains("不能与其他实例目录重叠")));
    }

    #[test]
    fn isolation_environment_is_scoped_to_the_child_process() {
        let root = tempfile::tempdir().unwrap();
        let isolated = IsolatedDesktop {
            home: root.path().join("profile"),
        };
        let mut command = Command::new(root.path().join("Antigravity.exe"));
        isolated.configure(&mut command);
        let env: std::collections::HashMap<_, _> = command.get_envs().collect();
        assert_eq!(
            env[std::ffi::OsStr::new("USERPROFILE")],
            Some(isolated.home.as_os_str())
        );
        assert_eq!(
            env[std::ffi::OsStr::new(FILE_STORAGE_ENV)],
            Some("1".as_ref())
        );
        assert_eq!(env[std::ffi::OsStr::new("JETSKI_OAUTH_TOKEN")], None);
    }
}
