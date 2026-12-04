//! 两个 VS Code 数据根入口的信任边界（集成测试，跑在独立进程里）。
//!
//! 为什么放在集成测试而不是 vscode_paths 的单元测试里：严格入口的候选集来自
//! 环境变量（Windows `APPDATA` / Linux `XDG_CONFIG_HOME` / macOS `HOME`），
//! 要测「严格入口在真实候选集下拒绝受管实例目录」就必须临时改写它。
//! 独立测试进程可以保证这次改写不会干扰 lib 单元测试中的并行用例；
//! 本文件内再用一把互斥锁串行化自己（默认并行执行时也不会互相踩）。
//!
//! 全部路径由 `std::env::temp_dir()` 构造，不依赖本机真实的 VS Code / APPDATA 内容。

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use cockpit_core::modules::vscode_paths::{
    resolve_installed_vscode_data_root, resolve_vscode_data_root, vscode_data_root_candidates,
};

static ENV_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

/// 候选集推导用的环境变量：改它就等于把「已安装的 VS Code 根目录」挪到临时目录。
#[cfg(target_os = "windows")]
const BASE_ENV: &str = "APPDATA";
#[cfg(target_os = "linux")]
const BASE_ENV: &str = "XDG_CONFIG_HOME";
#[cfg(target_os = "macos")]
const BASE_ENV: &str = "HOME";

struct EnvGuard {
    key: &'static str,
    previous: Option<std::ffi::OsString>,
}

impl EnvGuard {
    fn point_base_env_at(base: &Path) -> Self {
        let previous = std::env::var_os(BASE_ENV);
        std::env::set_var(BASE_ENV, base);
        Self {
            key: BASE_ENV,
            previous,
        }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match self.previous.as_ref() {
            Some(value) => std::env::set_var(self.key, value),
            None => std::env::remove_var(self.key),
        }
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cockpit-vscode-entries-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// 受管实例目录形态：<数据根>/instances/<platform>/<hash>
fn managed_instance_dir(base: &Path) -> PathBuf {
    base.join(".cockpit_tools")
        .join("instances")
        .join("github_copilot")
        .join("abc")
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
mod entries {
    use super::*;

    fn installed_root(base: &Path) -> PathBuf {
        if cfg!(target_os = "macos") {
            base.join("Library")
                .join("Application Support")
                .join("Code")
        } else {
            base.join("Code")
        }
    }

    #[test]
    fn strict_entry_rejects_managed_instance_dir() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        let base = temp_dir("strict-instance");
        let installed = installed_root(&base);
        std::fs::create_dir_all(&installed).unwrap();
        let instance = managed_instance_dir(&base);
        std::fs::create_dir_all(&instance).unwrap();

        let _guard = EnvGuard::point_base_env_at(&base);
        // 前置条件：候选集确实落在临时目录里，否则这条用例不成立。
        let candidates = vscode_data_root_candidates().expect("候选集应可推导");
        assert!(candidates.iter().any(|c| c == &installed));

        let err = resolve_installed_vscode_data_root(Some(instance.to_string_lossy().as_ref()))
            .expect_err("严格入口必须拒绝受管实例目录");
        assert!(err.contains("不在已知 VS Code data-root 候选集内"), "{err}");
        // 同一个路径走宽松入口必须通过：实例链依赖它。
        assert!(resolve_vscode_data_root(Some(instance.to_string_lossy().as_ref())).is_ok());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn strict_entry_accepts_exact_candidate_even_with_different_case_on_windows() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        let base = temp_dir("strict-candidate");
        let installed = installed_root(&base);
        std::fs::create_dir_all(&installed).unwrap();
        let _guard = EnvGuard::point_base_env_at(&base);

        // Windows 文件系统大小写不敏感，同一目录换大小写也必须接受。
        let given = if cfg!(target_os = "windows") {
            base.join("code").to_string_lossy().to_string()
        } else {
            installed.to_string_lossy().to_string()
        };
        let resolved = resolve_installed_vscode_data_root(Some(given.as_str()))
            .expect("精确候选必须被严格入口接受");
        assert_eq!(resolved, std::fs::canonicalize(&installed).unwrap());
        assert!(resolve_vscode_data_root(Some(given.as_str())).is_ok());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn strict_entry_rejects_missing_path() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        let base = temp_dir("missing");
        std::fs::create_dir_all(installed_root(&base)).unwrap();
        let _guard = EnvGuard::point_base_env_at(&base);
        let missing = base.join("does-not-exist").to_string_lossy().to_string();

        assert!(resolve_installed_vscode_data_root(Some(missing.as_str())).is_err());
        assert_eq!(
            resolve_vscode_data_root(Some(&missing)).unwrap(),
            PathBuf::from(missing)
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn strict_entry_none_or_blank_falls_back_to_installed_data_root() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        let base = temp_dir("fallback");
        let installed = installed_root(&base);
        std::fs::create_dir_all(&installed).unwrap();
        let _guard = EnvGuard::point_base_env_at(&base);

        // None / 空白字符串：与宽松入口同一行为，落到真实 VS Code 数据目录。
        let from_none = resolve_installed_vscode_data_root(None).expect("None 应回落");
        let from_blank = resolve_installed_vscode_data_root(Some("   ")).expect("空白应回落");
        let from_lenient = resolve_vscode_data_root(None).expect("宽松入口 None 应回落");
        assert_eq!(from_none, installed);
        assert_eq!(from_blank, installed);
        assert_eq!(from_none, from_lenient);

        let _ = std::fs::remove_dir_all(&base);
    }
}
