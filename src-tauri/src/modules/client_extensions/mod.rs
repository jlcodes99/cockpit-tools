//! 跨客户端与多实例的 MCP / Skills 扩展管理。
//!
//! 本模块只负责“发现目标客户端、解析共享 Skills 目录、聚合扩展条目”，
//! 具体的 MCP / Skills 读写分别位于 [`mcp_manager`] 与 [`skills_manager`]。
//! 所有磁盘与目录扫描逻辑都是同步的，Tauri 命令层会通过
//! `tauri::async_runtime::spawn_blocking` 在后台线程执行它们。

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::models::{InstanceLaunchMode, InstanceStore};
use crate::modules::{
    claude_instance, codex_instance, github_copilot_instance, t3code_account, t3code_instance,
    trae_account::TraePlatformKind, trae_instance,
};

pub mod catalog;
mod config_file;
mod library;
pub mod mcp_manager;
pub mod reload;
pub mod skills_manager;

/// 进程内扩展配置写入互斥锁。
///
/// Serialize library and MCP read/modify/write transactions. Skill staging, hashing,
/// directory replacement and snapshot reads use separate paths without this lock.
pub(crate) fn with_extension_write_lock<T>(
    f: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    static WRITE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let mutex = WRITE_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    f()
}

/// Codex 默认实例的目标 ID。
pub const CODEX_DEFAULT_TARGET_ID: &str = "codex:__default__";

/// 一个可被 MCP / Skills 管理覆盖的客户端目标。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionClientTarget {
    pub target_id: String,
    pub platform_key: String,
    pub display_name: String,
    pub is_instance: bool,
    pub is_default_instance: bool,
    pub detected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_error: Option<String>,
    pub supports_mcp: bool,
    pub mcp_read_only: bool,
    pub mcp_local_disable: bool,
    pub mcp_config_path: Option<String>,
    /// `Some("toml")` 或 `Some("json")`。
    pub mcp_format: Option<String>,
    pub supports_skills: bool,
    pub skills_read_only: bool,
    pub skills_dir_path: Option<String>,
    pub resolved_skills_dir_path: Option<String>,
    pub shared_skills_group_key: Option<String>,
    pub shared_skills_target_ids: Vec<String>,
    #[serde(default)]
    pub reads_agent_skills: bool,
}

/// 供发现逻辑与测试使用的 Codex 多开实例最小信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CodexInstanceRoot {
    pub id: String,
    pub name: String,
    pub user_data_dir: String,
}

/// Individual profiles use different application roots. A missing registry must never
/// cause an existing profile to be mistaken for the default one.
pub(crate) fn discover_targets() -> (Vec<ExtensionClientTarget>, Vec<String>) {
    let mut warnings = Vec::new();
    let Some(home) = dirs::home_dir() else {
        return (Vec::new(), vec!["HOME".into()]);
    };
    let mut profiles = |key: &str, store: Result<InstanceStore, String>| match store {
        Ok(store) => store.instances,
        Err(err) => {
            warnings.push(format!("{key}: {err}"));
            Vec::new()
        }
    };
    let codex = codex_instance::get_default_codex_home().unwrap_or_else(|_| home.join(".codex"));
    let roots = profiles("Codex", codex_instance::load_instance_store())
        .into_iter()
        .map(|i| CodexInstanceRoot {
            id: i.id,
            name: i.name,
            user_data_dir: i.user_data_dir,
        })
        .collect::<Vec<_>>();
    let mut targets = base_targets(&home, &codex, &roots);

    for i in profiles("Claude", claude_instance::load_instance_store()) {
        let root = PathBuf::from(&i.user_data_dir);
        if !root.is_absolute() {
            continue;
        }
        let (key, config, skills) = match i.launch_mode {
            InstanceLaunchMode::Cli => (
                "claude_code",
                claude_file(&home, &root),
                Some(root.join("skills")),
            ),
            InstanceLaunchMode::App => (
                "claude_desktop",
                root.join("claude_desktop_config.json"),
                None,
            ),
        };
        targets.push(client(key, key, &root, Some(config), skills).instance(&i.id, &i.name));
    }
    let t3_root = t3code_account::default_state_dir().unwrap_or_else(|_| home.join(".t3/userdata"));
    targets.push(client(
        "t3code",
        "T3 Code",
        &t3_root,
        Some(t3_root.join("settings.json")),
        None,
    ));
    for i in profiles("T3 Code", t3code_instance::load_instance_store()) {
        let root = Path::new(&i.user_data_dir);
        if !root.is_absolute() {
            continue;
        }
        let state = t3code_account::state_dir_for_instance_root(root);
        targets.push(
            client(
                "t3code",
                "T3 Code",
                root,
                Some(state.join("settings.json")),
                None,
            )
            .instance(&i.id, &i.name),
        );
    }

    let copilot = configured_root("COPILOT_HOME", home.join(".copilot"));
    if let Ok(root) = github_copilot_instance::get_default_vscode_user_data_dir() {
        targets.push(client(
            "vscode",
            "VS Code",
            &root,
            Some(root.join("User/mcp.json")),
            Some(copilot.join("skills")),
        ));
    }
    for i in profiles("VS Code", github_copilot_instance::load_instance_store()) {
        let root = Path::new(&i.user_data_dir);
        if root.is_absolute() {
            targets.push(
                client(
                    "vscode",
                    "VS Code",
                    root,
                    Some(root.join("User/mcp.json")),
                    Some(copilot.join("skills")),
                )
                .instance(&i.id, &i.name),
            );
        }
    }
    for (kind, key, label, folder) in [
        (TraePlatformKind::Trae, "trae", "TRAE", ".trae"),
        (TraePlatformKind::TraeCn, "trae_cn", "TRAE CN", ".trae-cn"),
        (TraePlatformKind::TraeSolo, "trae_solo", "TraeWork", ".trae"),
        (
            TraePlatformKind::TraeSoloCn,
            "trae_solo_cn",
            "TraeWork CN",
            ".trae-cn",
        ),
    ] {
        let build = |root: &Path| {
            let mcp = root.join("User/mcp.json");
            // TraeWork's store varies by edition. Surface a user file only if present.
            let config = (!key.contains("solo") || mcp.is_file()).then_some(mcp);
            client(
                key,
                label,
                root,
                config,
                Some(home.join(folder).join("skills")),
            )
        };
        if let Ok(root) = trae_instance::get_default_trae_user_data_dir_for_platform(kind) {
            targets.push(build(&root));
        }
        for i in profiles(label, trae_instance::load_instance_store_for_platform(kind)) {
            let root = Path::new(&i.user_data_dir);
            if root.is_absolute() {
                targets.push(build(root).instance(&i.id, &i.name));
            }
        }
    }
    use crate::modules::{
        grok_instance, minimax_code_instance, workbuddy_instance, zcode_instance,
    };
    for (key, label, mcp, store) in [
        (
            "workbuddy",
            "WorkBuddy",
            "mcp.json",
            workbuddy_instance::load_instance_store(),
        ),
        (
            "minimaxcode",
            "MiniMax Code",
            "mcp.json",
            minimax_code_instance::load_instance_store(),
        ),
        (
            "grok",
            "Grok Build",
            "config.toml",
            grok_instance::load_instance_store(),
        ),
        (
            "zcode",
            "ZCode",
            "cli/config.json",
            zcode_instance::load_instance_store(),
        ),
    ] {
        for i in profiles(label, store) {
            let mut root = PathBuf::from(&i.user_data_dir);
            if !root.is_absolute() {
                continue;
            }
            if key == "workbuddy" {
                let Ok((config, _)) =
                    workbuddy_instance::resolve_workbuddy_runtime_dirs(&i.user_data_dir)
                else {
                    continue;
                };
                root = config;
            } else if key == "zcode" {
                root = root.join("data/.zcode");
            }
            targets.push(
                client(
                    key,
                    label,
                    &root,
                    Some(root.join(mcp)),
                    Some(root.join("skills")),
                )
                .instance(&i.id, &i.name),
            );
        }
    }
    apply_skills_sharing(&mut targets);
    (targets, warnings)
}

impl ExtensionClientTarget {
    fn instance(mut self, id: &str, name: &str) -> Self {
        self.target_id = format!("{}:{id}", self.platform_key);
        self.display_name = name.to_owned();
        self.is_instance = true;
        self.is_default_instance = false;
        self
    }
}

fn client(
    key: &str,
    label: &str,
    root: &Path,
    mcp: Option<PathBuf>,
    skills: Option<PathBuf>,
) -> ExtensionClientTarget {
    let format = mcp.as_ref().map(|p| {
        if p.extension().is_some_and(|s| s == "toml") {
            "toml"
        } else {
            "json"
        }
    });
    ExtensionClientTarget {
        target_id: key.to_owned(),
        platform_key: key.to_owned(),
        display_name: label.to_owned(),
        is_instance: false,
        is_default_instance: true,
        read_error: None,
        detected: root.is_dir() || mcp.as_ref().is_some_and(|p| p.exists()),
        supports_mcp: mcp.is_some(),
        mcp_read_only: false,
        mcp_local_disable: mcp_manager::local_disable(key),
        mcp_config_path: mcp.map(|p| p.to_string_lossy().into_owned()),
        mcp_format: format.map(str::to_owned),
        supports_skills: skills.is_some(),
        skills_read_only: false,
        skills_dir_path: skills.map(|p| p.to_string_lossy().into_owned()),
        resolved_skills_dir_path: None,
        shared_skills_group_key: None,
        shared_skills_target_ids: Vec::new(),
        reads_agent_skills: matches!(key, "codex" | "gemini_cli" | "vscode" | "copilot_cli"),
    }
}

fn configured_root(name: &str, default: PathBuf) -> PathBuf {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or(default)
}

fn claude_file(home: &Path, root: &Path) -> PathBuf {
    if root.join(".config.json").is_file() {
        root.join(".config.json")
    } else if root == home.join(".claude") {
        home.join(".claude.json")
    } else {
        root.join(".claude.json")
    }
}

fn base_targets(
    home: &Path,
    default_home: &Path,
    instances: &[CodexInstanceRoot],
) -> Vec<ExtensionClientTarget> {
    let codex = |dir: &Path| {
        client(
            "codex",
            "Codex",
            dir,
            Some(dir.join("config.toml")),
            Some(dir.join("skills")),
        )
    };
    let mut default = codex(default_home);
    default.target_id = CODEX_DEFAULT_TARGET_ID.into();
    default.is_instance = true;
    let mut targets = vec![default];
    for i in instances {
        let root = Path::new(&i.user_data_dir);
        if root.is_absolute() && root != default_home {
            targets.push(codex(root).instance(&i.id, &i.name));
        }
    }
    let claude = home.join(".claude");
    targets.push(client(
        "claude_code",
        "Claude Code",
        &claude,
        Some(claude_file(home, &claude)),
        Some(claude.join("skills")),
    ));
    let desktop = claude_desktop_config_dir(home);
    targets.push(client(
        "claude_desktop",
        "Claude Desktop",
        &desktop,
        Some(desktop.join("claude_desktop_config.json")),
        None,
    ));
    for (key, label, dir, file) in [
        (
            "antigravity",
            "Antigravity",
            ".gemini/config",
            "mcp_config.json",
        ),
        ("cursor", "Cursor", ".cursor", "mcp.json"),
        ("workbuddy", "WorkBuddy", ".workbuddy", "mcp.json"),
        ("workbuddy_ai", "WorkBuddy AI", ".workbuddy-ai", "mcp.json"),
        ("kiro", "Kiro", ".kiro", "settings/mcp.json"),
        ("gemini_cli", "Gemini CLI", ".gemini", "settings.json"),
        (
            "windsurf",
            "Windsurf",
            ".codeium/windsurf",
            "mcp_config.json",
        ),
        ("qoder", "Qoder", ".qoder", "settings.json"),
        ("qoder_cn", "Qoder CN", ".qoder-cn", "settings.json"),
        ("grok", "Grok Build", ".grok", "config.toml"),
        ("zcode", "ZCode", ".zcode", "cli/config.json"),
        ("minimaxcode", "MiniMax Code", ".minimax", "mcp.json"),
        ("copilot_cli", "Copilot CLI", ".copilot", "mcp-config.json"),
    ] {
        let root = match key {
            "minimaxcode" => configured_root(
                "MINIMAX_DATA_DIR",
                configured_root("MAVIS_DATA_DIR", home.join(dir)),
            ),
            "grok" => configured_root("GROK_HOME", home.join(dir)),
            "copilot_cli" => configured_root("COPILOT_HOME", home.join(dir)),
            _ => home.join(dir),
        };
        targets.push(client(
            key,
            label,
            &root,
            Some(root.join(file)),
            Some(root.join("skills")),
        ));
    }
    let buddy = configured_root("CODEBUDDY_CONFIG_DIR", home.join(".codebuddy"));
    let legacy = if buddy == home.join(".codebuddy") {
        home
    } else {
        buddy.as_path()
    };
    let config = [
        buddy.join(".mcp.json"),
        buddy.join("mcp.json"),
        legacy.join(".codebuddy.json"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .unwrap_or_else(|| buddy.join(".mcp.json"));
    targets.push(client(
        "codebuddy",
        "CodeBuddy",
        &buddy,
        Some(config),
        Some(buddy.join("skills")),
    ));

    let agents = home.join(".agents/skills");
    targets.push(client(
        "agents",
        "~/.agents",
        &agents,
        None,
        Some(agents.clone()),
    ));
    #[cfg(windows)]
    let zed = dirs::config_dir()
        .unwrap_or_else(|| home.join("AppData/Roaming"))
        .join("Zed");
    #[cfg(not(windows))]
    let zed = configured_root("XDG_CONFIG_HOME", home.join(".config")).join("zed");
    targets.push(client(
        "zed",
        "Zed",
        &zed,
        Some(zed.join("settings.json")),
        Some(agents),
    ));
    // Keep legacy and built-in sources distinct from the current client write target.
    let legacy_mcp = home.join(".gemini/antigravity/mcp_config.json");
    if legacy_mcp.is_file() {
        targets.push(client(
            "ag_legacy_config",
            "Antigravity · Legacy",
            legacy_mcp.parent().unwrap(),
            Some(legacy_mcp.clone()),
            None,
        ));
    }
    for (key, label, dir) in [
        (
            "ag_legacy",
            "Antigravity · Legacy",
            home.join(".gemini/antigravity/skills"),
        ),
        (
            "ag_cli",
            "Antigravity CLI",
            home.join(".gemini/antigravity-cli/skills"),
        ),
        (
            "codex_system",
            "Codex · System",
            default_home.join("skills/.system"),
        ),
    ] {
        if dir.is_dir() {
            let mut src = client(key, label, &dir, None, Some(dir.clone()));
            src.skills_read_only = key == "codex_system";
            targets.push(src);
        }
    }
    targets
}

#[cfg(test)]
fn discover_targets_with_instance_roots(
    home: &Path,
    default: &Path,
    instances: &[CodexInstanceRoot],
) -> Vec<ExtensionClientTarget> {
    let mut t = base_targets(home, default, instances);
    apply_skills_sharing(&mut t);
    t
}

fn apply_skills_sharing(targets: &mut [ExtensionClientTarget]) {
    for target in targets.iter_mut() {
        if !target.supports_skills {
            continue;
        }
        let Some(dir) = target.skills_dir_path.as_deref().map(PathBuf::from) else {
            continue;
        };
        let (resolved, key) = resolve_skills_dir(&dir);
        target.resolved_skills_dir_path = Some(resolved.to_string_lossy().into_owned());
        target.shared_skills_group_key = Some(key);
    }

    let mut groups = std::collections::HashMap::<String, Vec<String>>::new();
    for target in targets.iter() {
        let Some(key) = target.shared_skills_group_key.as_ref() else {
            continue;
        };
        groups
            .entry(key.clone())
            .or_default()
            .push(target.target_id.clone());
    }

    for target in targets.iter_mut() {
        let Some(key) = target.shared_skills_group_key.as_ref() else {
            continue;
        };
        if let Some(ids) = groups.get(key) {
            target.shared_skills_target_ids = ids.clone();
        }
    }
}

/// 解析 Skills 目录的物理路径与分组键。
fn resolve_skills_dir(dir: &Path) -> (PathBuf, String) {
    if let Ok(canonical) = fs::canonicalize(dir) {
        let key = normalize_group_key(&canonical);
        return (canonical, key);
    }
    if let Ok(link) = fs::read_link(dir) {
        let target = if link.is_absolute() {
            link
        } else {
            dir.parent()
                .map(|parent| parent.join(&link))
                .unwrap_or(link)
        };
        if let Ok(canonical) = fs::canonicalize(&target) {
            let key = normalize_group_key(&canonical);
            return (canonical, key);
        }
        let normalized = lexical_normalize(&target);
        let key = normalize_group_key(&normalized);
        return (normalized, key);
    }
    let normalized = lexical_normalize(dir);
    let key = normalize_group_key(&normalized);
    (normalized, key)
}

fn normalize_group_key(path: &Path) -> String {
    #[cfg(windows)]
    {
        return path.to_string_lossy().replace('\\', "/").to_lowercase();
    }
    #[cfg(not(windows))]
    {
        path.to_string_lossy().into_owned()
    }
}

/// 词法规范化路径（不访问磁盘），用于目录暂不存在或悬空软链接时。
pub(crate) fn lexical_normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            Component::RootDir | Component::Prefix(_) => result.push(component.as_os_str()),
            Component::Normal(part) => result.push(part),
        }
    }
    result
}

#[cfg(target_os = "macos")]
fn claude_desktop_config_dir(home: &Path) -> PathBuf {
    home.join("Library")
        .join("Application Support")
        .join("Claude")
}

#[cfg(windows)]
fn claude_desktop_config_dir(home: &Path) -> PathBuf {
    match std::env::var_os("APPDATA") {
        Some(appdata) => PathBuf::from(appdata).join("Claude"),
        None => home.join("AppData").join("Roaming").join("Claude"),
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn claude_desktop_config_dir(home: &Path) -> PathBuf {
    home.join(".config").join("Claude")
}

#[cfg(all(test, unix))]
#[test]
fn isolated_matrix_roundtrip() {
    // Do not change HOME in the parallel test runner. Spawn this one test with
    // a synthetic HOME and Cockpit storage and exercise the production paths.
    const KEY: &str = "COCKPIT_MATRIX_TEST_ROOT";
    let Some(root) = std::env::var_os(KEY) else {
        let dir = tempfile::tempdir().unwrap();
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        let result = command
            .args([
                "--exact",
                "modules::client_extensions::isolated_matrix_roundtrip",
                "--nocapture",
            ])
            .env_clear()
            .env(KEY, dir.path())
            .env("HOME", dir.path())
            .env("COCKPIT_TOOLS_TEST_DATA_DIR", dir.path().join(".test"))
            .env("CODEX_HOME", dir.path().join(".codex"))
            .output()
            .unwrap();
        assert!(
            result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
            "{} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        return;
    };
    let home = PathBuf::from(root);
    assert_eq!(dirs::home_dir().unwrap(), home);
    assert!(library::root().unwrap().starts_with(&home));
    let id = "fixture-local";
    let mut spec = mcp_manager::McpServerSpec::default();
    spec.command = Some("fixture-never-run".into());
    spec.env.insert("TEST".into(), "sample".into());
    let mcp = mcp_manager::save_mcp_library(mcp_manager::SaveMcpLibraryRequest {
        server_id: id.into(),
        spec: spec.clone(),
        create: true,
    })
    .unwrap();
    assert!(mcp
        .entries
        .iter()
        .any(|entry| entry.in_library && entry.server_id == id));
    assert!(mcp.changed_target_ids.is_empty());
    let clients = vec![
        CODEX_DEFAULT_TARGET_ID.to_owned(),
        "cursor".into(),
        "workbuddy".into(),
    ];
    let mcp = mcp_manager::sync_mcp(vec![mcp_manager::SyncMcpRequest {
        server_id: id.into(),
        spec,
        target_ids: clients.clone(),
        from_library: true,
        enable_only: true,
    }])
    .unwrap();
    assert!(mcp.sync_errors.is_empty(), "{:?}", mcp.sync_errors);
    assert_eq!(mcp.changed_target_ids, clients.iter().cloned().collect());
    assert_eq!(
        mcp.entries
            .iter()
            .find(|e| e.server_id == id)
            .unwrap()
            .placements
            .len(),
        3
    );
    for enable in [false, true] {
        let view = mcp_manager::toggle_mcp(mcp_manager::ToggleMcpTargetRequest {
            target_id: "cursor".into(),
            server_id: id.into(),
            enabled: enable,
        })
        .unwrap();
        assert_eq!(view.changed_target_ids, ["cursor".to_owned()].into_iter().collect());
        let row = view.entries.iter().find(|e| e.server_id == id).unwrap();
        assert!(row
            .placements
            .iter()
            .all(|p| p.enabled == (enable || p.target_id != "cursor")));
    }
    let mcp = mcp_manager::remove_mcp(mcp_manager::RemoveMcpTargetsRequest {
        server_id: id.into(),
        target_ids: clients.clone(),
    })
    .unwrap();
    assert!(mcp.sync_errors.is_empty());
    assert!(mcp_manager::remove_mcp_library(id)
        .unwrap()
        .entries
        .iter()
        .all(|e| e.server_id != id));
    let local = home.join(id);
    fs::create_dir(&local).unwrap();
    fs::write(local.join("SKILL.md"), "# Fixture").unwrap();
    let view = skills_manager::import_skill_directory(&local).unwrap();
    assert!(view
        .entries
        .iter()
        .any(|e| e.skill_id == id && e.in_library));
    let view = skills_manager::sync_skill(vec![skills_manager::SyncSkillRequest {
        skill_id: id.into(),
        source_target_id: Some(library::SOURCE_ID.into()),
        target_ids: clients.clone(),
        install_only: true,
    }])
    .unwrap();
    assert!(view.sync_errors.is_empty(), "{:?}", view.sync_errors);
    assert_eq!(
        view.entries
            .iter()
            .find(|e| e.skill_id == id)
            .unwrap()
            .placements
            .len(),
        3
    );
    let docs = skills_manager::skill_detail(id.into(), Some("workbuddy".into())).unwrap();
    assert_eq!(docs.skill_md_content, "# Fixture");
    let view = skills_manager::remove_library_skill(id).unwrap();
    assert!(view
        .entries
        .iter()
        .any(|e| e.skill_id == id && !e.in_library));
    let view = skills_manager::remove_skill(skills_manager::RemoveSkillTargetsRequest {
        skill_id: id.into(),
        target_ids: clients,
    })
    .unwrap();
    assert!(view.sync_errors.is_empty());
    assert!(view.entries.iter().all(|e| e.skill_id != id));
    assert_eq!(
        fs::read_to_string(local.join("SKILL.md")).unwrap(),
        "# Fixture"
    );
}
