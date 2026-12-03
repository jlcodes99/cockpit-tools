use std::path::{Path, PathBuf};

/// 判断 VS Code 启动路径指向 Insiders 版还是稳定版。
///
/// 用于「用户显式配置了 vscode_app_path」时挑选对应的数据目录候选，
/// 路径片段匹配（大小写不敏感），兼容 Windows 可执行名与 macOS 应用包名。
pub(crate) fn vscode_launch_path_is_insiders(path: &str) -> bool {
    path.split(['/', '\\']).any(|part| {
        matches!(
            part.to_ascii_lowercase().as_str(),
            "visual studio code - insiders.app"
                | "microsoft vs code insiders"
                | "code - insiders.exe"
                | "code-insiders.exe"
                | "code-insiders"
        )
    })
}

pub fn vscode_data_root_candidates() -> Result<Vec<PathBuf>, String> {
    #[cfg(target_os = "windows")]
    {
        let appdata =
            std::env::var("APPDATA").map_err(|_| "无法获取 APPDATA 环境变量".to_string())?;
        let appdata = PathBuf::from(appdata);
        return Ok(vec![appdata.join("Code"), appdata.join("Code - Insiders")]);
    }

    #[cfg(target_os = "macos")]
    {
        let home = dirs::home_dir().ok_or("无法获取用户主目录")?;
        let base = home.join("Library").join("Application Support");
        return Ok(vec![base.join("Code"), base.join("Code - Insiders")]);
    }

    #[cfg(target_os = "linux")]
    {
        let base = if let Ok(xdg_config_home) = std::env::var("XDG_CONFIG_HOME") {
            let trimmed = xdg_config_home.trim();
            if trimmed.is_empty() {
                dirs::home_dir()
                    .ok_or("无法获取用户主目录".to_string())?
                    .join(".config")
            } else {
                PathBuf::from(trimmed)
            }
        } else {
            dirs::home_dir()
                .ok_or("无法获取用户主目录".to_string())?
                .join(".config")
        };
        return Ok(vec![base.join("Code"), base.join("Code - Insiders")]);
    }

    #[allow(unreachable_code)]
    Err("GitHub Copilot 仅支持 macOS、Windows 和 Linux".to_string())
}

pub fn resolve_preferred_vscode_data_root() -> Result<PathBuf, String> {
    let candidates = vscode_data_root_candidates()?;
    // 用户显式配置了启动路径时，按它指向的版本挑候选（Insiders / Stable），
    // 否则回到「优先取已存在的候选」。
    let configured = crate::modules::config::get_user_config().vscode_app_path;
    if !configured.trim().is_empty() {
        let index = usize::from(vscode_launch_path_is_insiders(&configured));
        return candidates
            .into_iter()
            .nth(index)
            .ok_or_else(|| "未找到 VS Code 候选目录".to_string());
    }
    for root in &candidates {
        if root.exists() {
            return Ok(root.clone());
        }
    }
    candidates
        .into_iter()
        .next()
        .ok_or_else(|| "未找到 VS Code 候选目录".to_string())
}

pub fn resolve_vscode_data_root_for_state_db() -> Result<PathBuf, String> {
    let candidates = vscode_data_root_candidates()?;
    for root in &candidates {
        if vscode_state_db_path(root).exists() || vscode_shared_storage_db_exists(root) {
            return Ok(root.clone());
        }
    }
    for root in &candidates {
        if root.exists() {
            return Ok(root.clone());
        }
    }
    candidates
        .into_iter()
        .next()
        .ok_or_else(|| "未找到 VS Code 候选目录".to_string())
}

/// 判断两个路径是否指向同一目录。
///
/// Windows 文件系统不区分大小写，同一个目录可以用任意大小写表示；
/// 直接比较 `PathBuf` 会把 `c:\users\me\appdata\roaming\code` 判成和
/// `C:\Users\me\AppData\Roaming\Code` 不同，从而拒绝合法路径。
/// canonicalize 成功时两侧大小写已归一，但 canonicalize 失败会回落到原始字符串，
/// 这时就必须按平台的比较语义来比。
fn same_path(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}
/// 把「路径必须存在且能 canonicalize」这条解析要求收敛到一处。
///
/// 不许回落到原始字符串比较：目录尚不存在时会被放行，而从校验到写入之间还有窗口
/// （TOCTOU），那段窗口里路径可被换成指向别处的目录联接。
/// 请求的路径本来就该存在（数据目录），解析不了就直接拒绝。
fn canonicalize_existing_data_root(given: &str) -> Result<PathBuf, String> {
    std::fs::canonicalize(given)
        .map_err(|e| format!("user_data_dir 路径不存在或无法解析: {given}（{e}）"))
}

/// 校验 user_data_dir 是否等于候选集之一（规范化后精确匹配后再做比较）。
///
/// 纯函数版本，便于单元测试；拒绝任意路径、路径穿越与符号链接逃逸。
/// 这是「严格入口」的判定内核：候选集由调用方给，不读环境。
pub(crate) fn validate_data_root_in(
    given: &str,
    candidates: &[PathBuf],
) -> Result<PathBuf, String> {
    // 两侧都必须能 canonicalize（理由见 canonicalize_existing_data_root）。
    let given_canon = canonicalize_existing_data_root(given)?;
    for cand in candidates {
        // 候选目录可能不存在（例如没装 Insiders），跳过而不是拿原始字符串比。
        let Ok(cand_canon) = std::fs::canonicalize(cand) else {
            continue;
        };
        if same_path(&given_canon, &cand_canon) {
            return Ok(cand_canon);
        }
    }
    Err(format!(
        "user_data_dir 不在已知 VS Code data-root 候选集内，已拒绝: {}（候选: {}）",
        given,
        candidates
            .iter()
            .map(|c| c.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

/// 宽松入口：只校验路径存在且可解析，不限制目录归属。
///
/// 用于信任调用方给出的数据根：
/// - 受管实例链，实例目录形如 `<数据根>/instances/<platform>/<hash>`
///   （data_paths::managed_instances_root_dir + InstancesManager buildDefaultPath）；
/// - 产品目录导入，例如 `%APPDATA%/CodeBuddy`、`%APPDATA%/CodeBuddy CN`、
///   `%APPDATA%/WorkBuddy`、`%APPDATA%/Antigravity IDE`。
///
/// 这些路径来自应用自身配置或进程发现，不是 IPC 直接透传的任意字符串，
/// 所以只保留「必须存在 + canonicalize」（TOCTOU 防线），不再要求属于候选集。
pub fn resolve_vscode_data_root(user_data_dir: Option<&str>) -> Result<PathBuf, String> {
    if let Some(raw) = user_data_dir {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return canonicalize_existing_data_root(trimmed);
        }
    }
    resolve_vscode_data_root_for_state_db()
}

/// 严格入口：只接受真正由 IPC 传入、不可信的 user_data_dir，必须落在候选集内。
///
/// 与 `resolve_vscode_data_root` 的唯一差别在 Some(_) 分支：除了 canonicalize，
/// 还要求规范化后的路径精确等于候选目录之一（Windows 大小写不敏感）。
/// None 或空白时与 `resolve_vscode_data_root` 同一行为：落到真实 VS Code 数据目录。
///
/// 目前唯一使用者是 `codebuddy_inject::inject_vscode_ext`（前端传 null 或用户选的路径）。
pub fn resolve_installed_vscode_data_root(user_data_dir: Option<&str>) -> Result<PathBuf, String> {
    match user_data_dir.map(str::trim).filter(|dir| !dir.is_empty()) {
        Some(dir) => {
            let candidates = vscode_data_root_candidates()?;
            validate_data_root_in(dir, &candidates)
        }
        None => resolve_vscode_data_root_for_state_db(),
    }
}

pub fn vscode_state_db_path(data_root: &Path) -> PathBuf {
    data_root
        .join("User")
        .join("globalStorage")
        .join("state.vscdb")
}

#[cfg(target_os = "windows")]
pub fn vscode_local_state_path(data_root: &Path) -> PathBuf {
    data_root.join("Local State")
}

#[cfg(target_os = "windows")]
pub fn vscode_shared_storage_db_path(data_root: &Path) -> Option<PathBuf> {
    let folder_name = data_root
        .file_name()
        .and_then(|value| value.to_str())
        .map(|name| {
            if name.eq_ignore_ascii_case("Code - Insiders") {
                ".vscode-shared-insiders"
            } else {
                ".vscode-shared"
            }
        })?;

    Some(
        dirs::home_dir()?
            .join(folder_name)
            .join("sharedStorage")
            .join("state.vscdb"),
    )
}

pub fn vscode_shared_storage_db_exists(data_root: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        vscode_shared_storage_db_path(data_root)
            .map(|path| path.exists())
            .unwrap_or(false)
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = data_root;
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cockpit-vscode-paths-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn accepts_exact_candidate() {
        let base = temp_dir("accept");
        let code = base.join("Code");
        std::fs::create_dir_all(&code).unwrap();
        let candidates = vec![code.clone(), base.join("Code - Insiders")];

        let resolved = validate_data_root_in(code.to_string_lossy().as_ref(), &candidates)
            .expect("候选路径应被接受");
        assert_eq!(resolved, std::fs::canonicalize(&code).unwrap());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn rejects_paths_outside_candidates() {
        let base = temp_dir("reject");
        let code = base.join("Code");
        let other = base.join("Evil");
        let nested = code.join("User");
        std::fs::create_dir_all(&code).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::create_dir_all(&nested).unwrap();
        let candidates = vec![code.clone()];

        // 同级的其他目录
        assert!(validate_data_root_in(other.to_string_lossy().as_ref(), &candidates).is_err());
        // 候选目录的子目录（前缀相同也不能接受）
        assert!(validate_data_root_in(nested.to_string_lossy().as_ref(), &candidates).is_err());
        // 不存在的任意路径
        assert!(validate_data_root_in(
            base.join("does-not-exist").to_string_lossy().as_ref(),
            &candidates
        )
        .is_err());
        // 路径穿越尝试
        assert!(validate_data_root_in("../../etc/passwd", &candidates).is_err());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn rejects_when_candidate_set_is_empty() {
        let base = temp_dir("empty");
        assert!(validate_data_root_in(base.to_string_lossy().as_ref(), &[]).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 受管实例目录形态：
    /// `data_paths::managed_instances_root_dir` = `<数据根>/instances/<platform>`，
    /// 实例自身 data_root = 该目录下再拼一层实例 hash。
    fn managed_instance_dir(base: &Path) -> PathBuf {
        base.join(".cockpit_tools")
            .join("instances")
            .join("github_copilot")
            .join("abc")
    }

    #[test]
    fn lenient_entry_accepts_managed_instance_dir_and_returns_canonical() {
        // 回归点：github_copilot_instance / codebuddy_instance 把实例目录当 user_data_dir
        // 传进来，宽松入口必须接受（旧实现按候选集精确匹配会拒绝）。
        let base = temp_dir("lenient-instance");
        let instance = managed_instance_dir(&base);
        std::fs::create_dir_all(&instance).unwrap();

        let resolved = resolve_vscode_data_root(Some(instance.to_string_lossy().as_ref()))
            .expect("受管实例目录是合法数据根");
        assert_eq!(resolved, std::fs::canonicalize(&instance).unwrap());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn lenient_entry_accepts_product_dir() {
        // 回归点：产品目录导入（codebuddy/workbuddy/antigravity）直接把产品目录传进来。
        let base = temp_dir("lenient-product");
        let product = base.join("CodeBuddy");
        std::fs::create_dir_all(&product).unwrap();

        let resolved = resolve_vscode_data_root(Some(product.to_string_lossy().as_ref()))
            .expect("产品目录是合法数据根");
        assert_eq!(resolved, std::fs::canonicalize(&product).unwrap());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn strict_rule_rejects_managed_instance_dir() {
        // 同一个实例目录：宽松入口接受，严格入口（IPC 不可信路径）必须拒绝。
        let base = temp_dir("strict-instance");
        let installed = base.join("Code");
        let instance = managed_instance_dir(&base);
        std::fs::create_dir_all(&installed).unwrap();
        std::fs::create_dir_all(&instance).unwrap();
        let candidates = vec![installed.clone()];

        assert!(
            validate_data_root_in(instance.to_string_lossy().as_ref(), &candidates).is_err(),
            "严格入口不得接受受管实例目录"
        );
        assert!(resolve_vscode_data_root(Some(instance.to_string_lossy().as_ref())).is_ok());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn public_strict_entry_rejects_managed_instance_dir() {
        // 不注入环境：临时目录下的实例目录永远不可能是 %APPDATA%/Code，
        // 所以严格入口在任何机器上都必须拒绝它。这条覆盖「严格入口被改成走宽松路径」的回归。
        let base = temp_dir("strict-public");
        let instance = managed_instance_dir(&base);
        std::fs::create_dir_all(&instance).unwrap();
        let given = instance.to_string_lossy().into_owned();

        assert!(resolve_vscode_data_root(Some(given.as_str())).is_ok());
        let err = resolve_installed_vscode_data_root(Some(given.as_str()))
            .expect_err("严格入口不得接受临时目录下的实例目录");
        // 候选集不可用（环境缺 APPDATA 等）时错误文案不同，这种情况只断言拒绝。
        if vscode_data_root_candidates().is_ok() {
            assert!(err.contains("不在已知 VS Code data-root 候选集内"), "{err}");
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn both_entries_reject_missing_paths() {
        // 两个入口都保留 TOCTOU 防线：路径必须先存在且能 canonicalize，不许回落字符串比较。
        let base = temp_dir("missing");
        let installed = base.join("Code");
        std::fs::create_dir_all(&installed).unwrap();
        let candidates = vec![installed.clone()];
        let missing = base.join("does-not-exist");

        assert!(resolve_vscode_data_root(Some(missing.to_string_lossy().as_ref())).is_err());
        assert!(
            resolve_installed_vscode_data_root(Some(missing.to_string_lossy().as_ref())).is_err()
        );
        assert!(validate_data_root_in(missing.to_string_lossy().as_ref(), &candidates).is_err());
        // 实例目录不存在时同样拒绝（宽松入口不是「随便什么路径都放行」）。
        let missing_instance = managed_instance_dir(&base);
        assert!(
            resolve_vscode_data_root(Some(missing_instance.to_string_lossy().as_ref())).is_err()
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn candidate_match_follows_platform_case_semantics() {
        // 同一目录换大小写：Windows 必须接受，大小写敏感平台上是另一个路径、必须拒绝。
        let base = temp_dir("case-match");
        let code = base.join("Code");
        std::fs::create_dir_all(&code).unwrap();
        let candidates = vec![code.clone()];
        let lowered = base.join("code");

        let result = validate_data_root_in(lowered.to_string_lossy().as_ref(), &candidates);
        if cfg!(target_os = "windows") {
            assert_eq!(
                result.expect("Windows 下大小写不同仍是同一目录"),
                std::fs::canonicalize(&code).unwrap()
            );
        } else {
            assert!(result.is_err(), "大小写敏感平台不应把 code 判成 Code");
        }

        let _ = std::fs::remove_dir_all(&base);
    }
    #[test]
    fn path_comparison_follows_platform_case_semantics() {
        // Windows 上同一目录可用不同大小写表示，必须判等；其他平台保持区分。
        let a = Path::new(r"C:\Users\me\AppData\Roaming\Code");
        let b = Path::new(r"c:\users\me\appdata\roaming\code");
        assert_eq!(same_path(a, b), cfg!(target_os = "windows"));
        // 完全相同的路径在任何平台都相等。
        assert!(same_path(a, a));
        // 真正不同的路径不能判等。
        assert!(!same_path(a, Path::new(r"C:\Users\me\AppData\Roaming\Code - Insiders")));
    }
}
