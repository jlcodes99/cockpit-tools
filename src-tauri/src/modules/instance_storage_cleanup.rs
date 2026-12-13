//! Explicit, fail-closed cleanup of unregistered managed instance directories.
use std::collections::{BTreeSet, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::modules;

static CLEANUP_OPERATION: Mutex<()> = Mutex::new(());
static INSTANCE_CREATION: RwLock<()> = RwLock::new(());

/// Creation/import never waits for a cleanup operation on the UI path.
pub fn protect_instance_creation() -> Result<RwLockReadGuard<'static, ()>, String> {
    INSTANCE_CREATION
        .try_read()
        .map_err(|_| "Instance storage cleanup is busy; please retry".into())
}

#[derive(Debug, Serialize)]
pub struct OrphanInstanceDir {
    pub path: String,
    pub platform: String,
    pub bytes: Option<u64>,
    #[serde(rename = "sizeError")]
    pub size_error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupPreview {
    pub directories: Vec<OrphanInstanceDir>,
    pub skipped_clients: BTreeSet<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct CleanupFailure {
    pub path: String,
    pub error: String,
}

#[derive(Debug, Default, Serialize)]
pub struct CleanupResult {
    pub deleted: Vec<String>,
    pub failed: Vec<CleanupFailure>,
    #[serde(rename = "freeSpaceChangeBytes")]
    pub free_space_change_bytes: Option<i64>,
    #[serde(rename = "skippedClients")]
    pub skipped_clients: BTreeSet<&'static str>,
}

struct PlatformRoot {
    platform: String,
    root: PathBuf,
}

#[derive(Deserialize)]
struct Registry {
    instances: Vec<RegistryEntry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegistryEntry {
    #[serde(default)]
    id: Option<String>,
    user_data_dir: String,
}

struct Protection {
    paths: Vec<PathBuf>,
    process_text: Vec<String>,
    runtime_paths: Vec<PathBuf>,
}

pub(super) fn path_key(path: &Path) -> PathBuf {
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    #[cfg(windows)]
    {
        let value = path.to_string_lossy().replace('/', "\\").to_lowercase();
        let value = if let Some(value) = value.strip_prefix("\\\\?\\unc\\") {
            format!("\\\\{}", value)
        } else {
            value.strip_prefix("\\\\?\\").unwrap_or(&value).to_string()
        };
        return PathBuf::from(value);
    }
    #[cfg(not(windows))]
    path
}

fn overlaps(left: &Path, right: &Path) -> bool {
    left.starts_with(right) || right.starts_with(left)
}

fn app_data_hash(home: &Path) -> String {
    // Match the desktop launcher's exact formula. Unlike comparison keys, the
    // Windows canonical extended prefix is intentionally retained in this hash.
    let resolved = fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    let normalized = resolved.to_string_lossy().to_string();
    #[cfg(windows)]
    let normalized = normalized.replace('/', "\\").to_lowercase();
    format!("{:x}", md5::compute(normalized.as_bytes()))
}

fn process_paths(values: &[String]) -> Vec<PathBuf> {
    let paths: HashSet<_> = values
        .iter()
        .filter_map(|value| {
            let value = value
                .split_once('=')
                .map(|(_, value)| value)
                .unwrap_or(value);
            let value = value.trim_matches(|character| character == '\'' || character == '"');
            Path::new(value).is_absolute().then(|| PathBuf::from(value))
        })
        .collect();
    paths.iter().map(|path| path_key(path)).collect()
}

fn is_registry(name: &str) -> bool {
    // CodeBuddy CLI stores launch presets. Its profiles live outside the managed roots.
    name != modules::codebuddy_cli::INSTANCES_FILE
        && (name == "instances.json" || name.ends_with("_instances.json"))
}

fn registered_references(
    data: &Path,
    include_backups: bool,
) -> Result<Vec<RegistryEntry>, String> {
    let (active, profiles) = modules::instance_registry::active_references(data)?;
    let mut references: Vec<_> = profiles.into_iter().map(|(id, user_data_dir)| RegistryEntry {
        id: Some(id),
        user_data_dir,
    }).collect();
    for entry in fs::read_dir(data).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some((original, _)) = name.split_once(".invalid-json.") {
            if (is_registry(original) && !active.contains(original))
                || (include_backups && original == "codex_local_access_takeover_backups.json")
            {
                return Err(format!("Quarantined instance or recovery registry requires recovery: {name}"));
            }
        }
        let base = if include_backups { name.strip_suffix(".bak").unwrap_or(&name) } else { &name };
        if !is_registry(base) || active.contains(base) {
            continue;
        }
        let path = entry.path();
        let content = match fs::read_to_string(&path) {
            Ok(content) => content,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("Cannot read {}: {error}", path.display())),
        };
        let registry: Registry = serde_json::from_str(&content).map_err(|error| {
            format!("Cannot safely read instance registry {}: {error}", path.display())
        })?;
        references.extend(registry.instances);
    }
    Ok(references)
}

pub(super) fn registered_instance_paths(data: &Path) -> Result<Vec<PathBuf>, String> {
    registered_references(data, false).map(|rows| rows.into_iter()
        .map(|entry| PathBuf::from(entry.user_data_dir)).collect())
}

fn roots_and_defaults() -> Result<(Vec<PlatformRoot>, Vec<PathBuf>), String> {
    let mut roots = Vec::new();
    let mut defaults = Vec::new();
    macro_rules! platform {
        ($name:expr, $module:ident) => {{
            let value = modules::$module::get_instance_defaults()?;
            roots.push(PlatformRoot {
                platform: $name.into(),
                root: PathBuf::from(value.root_dir),
            });
            defaults.push(path_key(Path::new(&value.default_user_data_dir)));
        }};
    }
    platform!("antigravity", instance);
    platform!("antigravity-legacy", antigravity_legacy_instance);
    platform!("codex", codex_instance);
    platform!("claude", claude_instance);
    platform!("github_copilot", github_copilot_instance);
    platform!("windsurf", windsurf_instance);
    platform!("cursor", cursor_instance);
    platform!("kiro", kiro_instance);
    platform!("codebuddy", codebuddy_instance);
    platform!("codebuddy_cn", codebuddy_cn_instance);
    platform!("qoder", qoder_instance);
    platform!("workbuddy", workbuddy_instance);
    platform!("minimax_code", minimax_code_instance);
    platform!("zcode", zcode_instance);
    platform!("t3code", t3code_instance);
    platform!("grok", grok_instance);
    use modules::trae_account::TraePlatformKind;
    for (name, kind) in [
        ("trae", TraePlatformKind::Trae),
        ("trae-solo", TraePlatformKind::TraeSolo),
        ("trae-cn", TraePlatformKind::TraeCn),
        ("trae-solo-cn", TraePlatformKind::TraeSoloCn),
    ] {
        roots.push(PlatformRoot {
            platform: name.into(),
            root: modules::trae_instance::get_default_instances_root_dir_for_platform(kind)?,
        });
        defaults.push(path_key(
            &modules::trae_instance::get_default_trae_user_data_dir_for_platform(kind)?,
        ));
    }
    defaults.push(path_key(
        &modules::claude_instance::get_default_claude_cli_config_dir()?,
    ));
    // The host itself can inherit a managed CODEX_HOME; the official desktop's
    // default home remains protected independently of that environment override.
    if let Some(home) = dirs::home_dir() {
        defaults.push(path_key(&home.join(".codex")));
    }
    roots.push(PlatformRoot {
        platform: "codex-app-data".into(),
        root: modules::account::get_data_dir()?.join("instances/codex-app-data"),
    });
    for root in &mut roots {
        root.root = modules::data_paths::without_compatibility_alias(&root.root);
    }
    // Several legacy platform getters still resolve production paths even in a dev
    // process. Never use a dev registry to authorize deletion in production data.
    let data = modules::account::get_data_dir()?;
    roots.retain(|root| root_is_in_data_dir(root, &data));
    Ok((roots, defaults))
}

fn root_is_in_data_dir(root: &PlatformRoot, data: &Path) -> bool {
    root.root.parent().map(path_key) == Some(path_key(&data.join("instances")))
}

/// Imported/custom profiles are not owned by Cockpit. Removing their registry
/// entry must never authorize moving the enclosing user directory to the trash.
pub fn can_delete_registered_instance_directory(path: &Path) -> Result<bool, String> {
    let (roots, defaults) = roots_and_defaults()?;
    if !is_registered_instance_directory_owned(path, &roots, &defaults)? {
        return Ok(false);
    }
    let data = modules::account::get_data_dir()?;
    let Some(owner) = modules::instance_directory_ownership::owner(path)? else {
        return Ok(false);
    };
    if !has_matching_registered_owner(path, &data, &owner)? {
        return Ok(false);
    }
    has_only_one_registered_owner(path, &data, &roots, &defaults)
}

fn has_matching_registered_owner(path: &Path, data: &Path, owner: &str) -> Result<bool, String> {
    let target = path_key(path);
    let mut found = false;
    for entry in registered_references(data, false)? {
        if path_key(Path::new(&entry.user_data_dir)) == target {
            if entry.id.as_deref() != Some(owner) {
                return Ok(false);
            }
            found = true;
        }
    }
    Ok(found)
}

pub(crate) fn path_has_link_ancestor(path: &Path) -> Result<bool, String> {
    has_link_ancestor(path)
}

// The deleting record is still present. Allow its sole exact reference, but
// preserve directories shared across registries or containing other profiles.
fn has_only_one_registered_owner(
    path: &Path,
    data: &Path,
    roots: &[PlatformRoot],
    defaults: &[PathBuf],
) -> Result<bool, String> {
    let target = path_key(path);
    let app_root = roots.iter().find(|root| root.platform == "codex-app-data");
    let app_data_target =
        app_root.is_some_and(|root| target.parent() == Some(path_key(&root.root).as_path()));
    if app_data_target
        && defaults.iter().any(|home| {
            app_root.is_some_and(|root| path_key(&root.root.join(app_data_hash(home))) == target)
        })
    {
        return Ok(false);
    }
    let mut owners = 0;
    for entry in registered_references(data, false)? {
        let reference = Path::new(entry.user_data_dir.trim());
        if !reference.is_absolute() {
            return Ok(false);
        }
        let key = path_key(reference);
        let references_app_data = app_data_target
            && app_root.is_some_and(|root| {
                path_key(&root.root.join(app_data_hash(reference))) == target
            });
        if key == target || references_app_data {
            owners += 1;
        } else if overlaps(&key, &target) {
            return Ok(false);
        }
    }
    Ok(owners <= 1)
}

fn is_registered_instance_directory_owned(
    path: &Path,
    roots: &[PlatformRoot],
    defaults: &[PathBuf],
) -> Result<bool, String> {
    let unaliased = modules::data_paths::without_compatibility_alias(path);
    let path = unaliased.as_path();
    if !path.is_absolute()
        || path
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
        || has_link_ancestor(path)?
    {
        return Ok(false);
    }
    let metadata = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    if !metadata.is_dir() || is_link(&metadata) {
        return Ok(false);
    }
    if modules::instance_directory_ownership::owner(path)?.is_none() {
        return Ok(false);
    }
    let key = path_key(path);
    if defaults.iter().any(|default| overlaps(&key, default)) {
        return Ok(false);
    }
    // Require a direct child, not a root, ancestor, nested workspace, or a path
    // whose spelling merely starts with a managed root's name.
    for root in roots {
        if has_link_ancestor(&root.root)? || key.parent() != Some(path_key(&root.root).as_path()) {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // A mounted volume is not an instance directory, even if mounted
            // directly below a managed root.
            let parent_metadata = fs::metadata(&root.root).map_err(|error| error.to_string())?;
            if metadata.dev() != parent_metadata.dev() {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    Ok(false)
}

fn read_recovery_paths(path: &Path, protected: &mut Vec<PathBuf>) -> Result<(), String> {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(format!(
                "Cannot read recovery state {}: {}",
                path.display(),
                e
            ))
        }
    };
    #[derive(Deserialize)]
    struct RecoveryState {
        profiles: Vec<RecoveryProfile>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RecoveryProfile {
        profile_dir: String,
    }
    let state: RecoveryState = serde_json::from_str(&content)
        .map_err(|e| format!("Invalid recovery state {}: {}", path.display(), e))?;
    for profile in state.profiles {
        let path = Path::new(profile.profile_dir.trim());
        if !path.is_absolute() {
            return Err("Invalid profile directory in recovery state".into());
        }
        protected.push(path_key(path));
    }
    Ok(())
}

struct CleanupContext {
    data: PathBuf,
    roots: Vec<PlatformRoot>,
    defaults: Vec<PathBuf>,
    process_text: Vec<String>,
    skipped_clients: BTreeSet<&'static str>,
}

impl CleanupContext {
    fn record_process(
        &mut self,
        name: &OsStr,
        cmd: &[OsString],
        environ: &[OsString],
        cwd: Option<&Path>,
    ) {
        if cmd.is_empty() && cwd.is_none() {
            // Without arguments we cannot tell which variant owns this process.
            // Remove the entire family from the allowed roots, never from the
            // cross-platform registry, default path or runtime protections.
            const CLIENTS: &[(&str, &str, &[&str])] = &[
                ("codex", "Codex", &["codex", "codex-app-data"]),
                ("claude", "Claude", &["claude"]),
                (
                    "antigravity",
                    "Antigravity",
                    &["antigravity", "antigravity-legacy"],
                ),
                ("windsurf", "Windsurf", &["windsurf"]),
                ("cursor", "Cursor", &["cursor"]),
                ("kiro", "Kiro", &["kiro"]),
                (
                    "trae",
                    "Trae",
                    &["trae", "trae-cn", "trae-solo", "trae-solo-cn"],
                ),
                ("codebuddy", "CodeBuddy", &["codebuddy", "codebuddy_cn"]),
                ("workbuddy", "WorkBuddy", &["workbuddy"]),
                ("qoder", "Qoder", &["qoder"]),
                ("zcode", "ZCode", &["zcode"]),
                ("t3code", "T3 Code", &["t3code"]),
                ("t3 code", "T3 Code", &["t3code"]),
                ("grok", "Grok", &["grok"]),
            ];
            let name = name.to_string_lossy().to_lowercase();
            for &(marker, client, platforms) in CLIENTS {
                if name.contains(marker) {
                    let count = self.roots.len();
                    self.roots
                        .retain(|root| !platforms.contains(&root.platform.as_str()));
                    if self.roots.len() != count {
                        self.skipped_clients.insert(client);
                    }
                }
            }
        }
        for value in cmd.iter().chain(environ) {
            self.process_text.push(value.to_string_lossy().into_owned());
        }
        if let Some(cwd) = cwd {
            self.process_text.push(cwd.to_string_lossy().into_owned());
        }
    }
}

fn cleanup_context() -> Result<CleanupContext, String> {
    let (roots, defaults) = roots_and_defaults()?;
    let mut context = CleanupContext {
        data: modules::account::get_data_dir()?,
        roots,
        defaults,
        process_text: Vec::new(),
        skipped_clients: BTreeSet::new(),
    };
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::Always)
            .with_cwd(UpdateKind::Always)
            .with_environ(UpdateKind::Always),
    );
    if system.processes().is_empty() {
        return Err("Cannot inspect running processes safely".into());
    }
    for process in system.processes().values() {
        context.record_process(
            process.name(),
            process.cmd(),
            process.environ(),
            process.cwd(),
        );
    }
    #[cfg(windows)]
    {
        context.process_text = context
            .process_text
            .into_iter()
            .map(|value| value.replace('/', "\\").to_lowercase())
            .collect();
    }
    Ok(context)
}

fn collect_protection(
    data: &Path,
    roots: &[PlatformRoot],
    defaults: Vec<PathBuf>,
    process_text: Vec<String>,
) -> Result<Protection, String> {
    let runtime_paths = process_paths(&process_text);
    collect_protection_with_runtime(data, roots, defaults, process_text, runtime_paths)
}

fn collect_protection_with_runtime(
    data: &Path,
    roots: &[PlatformRoot],
    defaults: Vec<PathBuf>,
    process_text: Vec<String>,
    runtime_paths: Vec<PathBuf>,
) -> Result<Protection, String> {
    let mut paths: Vec<_> = defaults.iter().map(|path| path_key(path)).collect();
    // Root scanning is an explicit platform allowlist, but references also include
    // legacy or future registries: any platform may register a custom shared path.
    for entry in registered_references(data, true)? {
        let value = entry.user_data_dir.trim();
        if value.is_empty() || !Path::new(value).is_absolute() {
            return Err("Invalid directory in instance registry".into());
        }
        paths.push(path_key(Path::new(value)));
        // Keep both spellings: symlinks may disappear between scans.
        paths.push(PathBuf::from(value));
    }
    for name in [
        "codex_local_access_takeover_backups.json",
        "codex_local_access_takeover_backups.json.bak",
    ] {
        read_recovery_paths(&data.join(name), &mut paths)?;
    }
    if let Some(app_root) = roots.iter().find(|root| root.platform == "codex-app-data") {
        // Hash every registered/default path conservatively; this also covers custom Codex homes.
        let mut homes = paths.clone();
        for value in &process_text {
            if let Some(home) = value
                .strip_prefix("CODEX_HOME=")
                .or_else(|| value.strip_prefix("codex_home="))
            {
                homes.push(PathBuf::from(home));
            }
        }
        for root in roots.iter().filter(|root| root.platform == "codex") {
            if root.root.is_dir() && can_scan_instance_root(&root.root, data)? {
                for entry in fs::read_dir(&root.root).map_err(|error| error.to_string())? {
                    let entry = entry.map_err(|error| error.to_string())?;
                    let key = path_key(&entry.path());
                    let app_path = path_key(&app_root.root.join(app_data_hash(&entry.path())));
                    if process_text.iter().any(|value| {
                        value.contains(key.to_string_lossy().as_ref())
                            || value.contains(app_path.to_string_lossy().as_ref())
                    }) || runtime_paths
                        .iter()
                        .any(|path| path.starts_with(&key) || path.starts_with(&app_path))
                    {
                        homes.push(entry.path());
                        paths.push(key);
                    }
                }
            }
        }
        for home in homes {
            paths.push(path_key(&app_root.root.join(app_data_hash(&home))));
        }
    }
    Ok(Protection {
        paths,
        process_text,
        runtime_paths,
    })
}

fn protected(path: &Path, protection: &Protection) -> bool {
    let key = path_key(path);
    if protection.paths.iter().any(|saved| overlaps(&key, saved)) {
        return true;
    }
    // A process working in HOME (or exporting HOME) does not own every child
    // directory. Only references to this candidate or its contents protect it.
    if protection
        .runtime_paths
        .iter()
        .any(|path| path.starts_with(&key))
    {
        return true;
    }
    let text = key.to_string_lossy();
    protection
        .process_text
        .iter()
        .any(|value| value.contains(text.as_ref()))
}

pub(super) fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Junctions and all other reparse points must be excluded too.
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn has_link_ancestor(path: &Path) -> Result<bool, String> {
    for ancestor in path.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(metadata) if is_link(&metadata) => return Ok(true),
            Ok(_) => (),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(false)
}

fn can_scan_instance_root(root: &Path, data: &Path) -> Result<bool, String> {
    if !has_link_ancestor(root)? {
        return Ok(true);
    }
    // Resolve ancestors above the configured data directory only. A link at
    // the data directory itself or inside its instance storage remains excluded.
    let Ok(relative) = root.strip_prefix(data.join("instances")) else {
        return Ok(false);
    };
    let mut components = relative.components();
    if !matches!(components.next(), Some(std::path::Component::Normal(_)))
        || components.next().is_some()
        || is_link(&fs::symlink_metadata(data).map_err(|error| error.to_string())?)
    {
        return Ok(false);
    }
    let resolved = data.canonicalize().map_err(|error| error.to_string())?;
    Ok(!has_link_ancestor(&resolved.join("instances").join(relative))?)
}

#[derive(Serialize, Deserialize)]
struct CleanupJournal {
    original: PathBuf,
}

fn journal_path(path: &Path) -> PathBuf {
    path.with_extension("cleanup.json")
}

fn read_cleanup_journal(path: &Path) -> Result<Option<CleanupJournal>, String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let Some(id) = name.strip_prefix(".cleanup-") else {
        return Ok(None);
    };
    if uuid::Uuid::parse_str(id).is_err() {
        return Ok(None);
    }
    let journal_path = journal_path(path);
    let metadata = fs::symlink_metadata(&journal_path).map_err(|error| error.to_string())?;
    if is_link(&metadata) || !metadata.is_file() || metadata.len() > 16_384 {
        return Err(format!(
            "Invalid cleanup recovery record: {}",
            journal_path.display()
        ));
    }
    let journal: CleanupJournal = serde_json::from_str(
        &fs::read_to_string(&journal_path).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    if journal.original.parent() != path.parent()
        || journal.original.file_name().is_none()
        || journal
            .original
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with('.')
    {
        return Err("Invalid cleanup recovery directory".into());
    }
    Ok(Some(journal))
}

fn candidate_paths(
    roots: &[PlatformRoot],
    protection: &Protection,
    data: &Path,
) -> Result<Vec<(String, PathBuf)>, String> {
    let mut result = Vec::new();
    for root in roots {
        let metadata = match fs::symlink_metadata(&root.root) {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.to_string()),
        };
        if !metadata.is_dir() || !can_scan_instance_root(&root.root, data)? {
            continue;
        }
        for entry in fs::read_dir(&root.root).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if !metadata.is_dir() || is_link(&metadata) {
                continue;
            }
            if entry.file_name().to_string_lossy().starts_with('.') {
                match read_cleanup_journal(&path)? {
                    Some(journal) if !protected(&journal.original, protection) => (),
                    _ => continue,
                }
            }
            if !protected(&path, protection) {
                result.push((root.platform.clone(), path));
            }
        }
    }
    Ok(result)
}

fn directory_bytes(path: &Path, deadline: Instant) -> Result<u64, String> {
    let mut pending = vec![path.to_path_buf()];
    let mut bytes = 0u64;
    let mut visited = 0usize;
    while let Some(path) = pending.pop() {
        if Instant::now() > deadline {
            return Err("Instance storage scan timed out; retry with fewer files".into());
        }
        for entry in fs::read_dir(path).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let metadata = fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
            if is_link(&metadata) {
                continue;
            }
            if metadata.is_dir() {
                pending.push(entry.path());
            } else {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    bytes = bytes.saturating_add(metadata.blocks().saturating_mul(512));
                }
                #[cfg(not(unix))]
                {
                    bytes = bytes.saturating_add(metadata.len());
                }
            }
            visited += 1;
            if visited > 2_000_000 {
                return Err("Instance storage scan file limit exceeded".into());
            }
            if visited % 256 == 0 {
                std::thread::yield_now();
                if Instant::now() > deadline {
                    return Err("Instance storage scan timed out".into());
                }
            }
        }
    }
    Ok(bytes)
}

pub fn scan_orphan_instance_dirs() -> Result<CleanupPreview, String> {
    let _operation = CLEANUP_OPERATION
        .try_lock()
        .map_err(|_| "Instance storage cleanup is busy; please retry")?;
    scan_snapshot(cleanup_context()?)
}

fn scan_snapshot(context: CleanupContext) -> Result<CleanupPreview, String> {
    let CleanupContext {
        data,
        roots,
        defaults,
        process_text,
        skipped_clients,
    } = context;
    let protection = collect_protection(&data, &roots, defaults, process_text)?;
    modules::logger::log_info("[Instance cleanup] Manual scan started");
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut rows = Vec::new();
    for (platform, path) in candidate_paths(&roots, &protection, &data)? {
        let (bytes, size_error) = match directory_bytes(&path, deadline) {
            Ok(bytes) => (Some(bytes), None),
            Err(error) => {
                modules::logger::log_warn(&format!(
                    "[Instance cleanup] Size scan failed: path={}, error={}",
                    path.display(),
                    error
                ));
                (None, Some(error))
            }
        };
        rows.push(OrphanInstanceDir {
            bytes,
            size_error,
            path: path.to_string_lossy().into_owned(),
            platform,
        });
    }
    rows.sort_by(|left, right| right.bytes.cmp(&left.bytes));
    modules::logger::log_info(&format!(
        "[Instance cleanup] Manual scan completed: candidates={}, skipped_clients={skipped_clients:?}",
        rows.len()
    ));
    Ok(CleanupPreview {
        directories: rows,
        skipped_clients,
    })
}

pub(super) fn remove_directory_bounded(
    path: &Path,
    deadline: Instant,
    max_entries: usize,
) -> Result<(), String> {
    remove_directory_bounded_with(path, deadline, max_entries, |_, _| Ok(()))
}

pub(super) fn remove_owned_runtime_directory(path: &Path) -> Result<(), String> {
    remove_directory_bounded_with(
        path,
        Instant::now() + Duration::from_secs(30),
        250_000,
        make_isolated_directory_writable,
    )
}

fn make_isolated_directory_writable(
    directory: &Path,
    metadata: &fs::Metadata,
) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::io::{Error, ErrorKind};
        use std::os::fd::{AsRawFd, FromRawFd};
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        use std::path::Component;

        // SAFETY: geteuid takes no arguments and has no memory preconditions.
        let owner = unsafe { libc::geteuid() };
        if metadata.mode() & 0o200 != 0 || metadata.uid() != owner {
            return Ok(());
        }

        // Open each component relative to its parent so a replaced path cannot
        // redirect chmod through a symlink. Change permissions on the verified inode.
        let relative = directory.strip_prefix("/").map_err(Error::other)?;
        let mut handle = fs::File::open("/")?;
        for component in relative.components() {
            let Component::Normal(name) = component else {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "Invalid directory component",
                ));
            };
            let name = CString::new(name.as_bytes())?;
            // SAFETY: the parent handle and NUL-terminated component live through the call.
            let fd = unsafe {
                libc::openat(
                    handle.as_raw_fd(),
                    name.as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                )
            };
            if fd < 0 {
                return Err(Error::last_os_error());
            }
            // SAFETY: successful openat returned a new descriptor owned by this call.
            handle = unsafe { fs::File::from_raw_fd(fd) };
        }
        let current = handle.metadata()?;
        if current.dev() != metadata.dev()
            || current.ino() != metadata.ino()
            || current.uid() != owner
        {
            return Err(Error::other("Directory changed during cleanup"));
        }
        handle.set_permissions(fs::Permissions::from_mode(current.mode() | 0o200))
    }
    #[cfg(not(unix))]
    {
        let _ = (directory, metadata);
        Ok(())
    }
}

fn remove_directory_bounded_with(
    path: &Path,
    deadline: Instant,
    max_entries: usize,
    prepare_directory: impl Fn(&Path, &fs::Metadata) -> std::io::Result<()>,
) -> Result<(), String> {
    let error_at = |path: &Path, error| format!("{}: {error}", path.display());
    let mut pending = vec![(path.to_path_buf(), false)];
    let mut visited = 0usize;
    while let Some((directory, remove)) = pending.pop() {
        if Instant::now() > deadline {
            return Err("Cleanup time limit reached; retry to continue".into());
        }
        if remove {
            fs::remove_dir(&directory).map_err(|error| error_at(&directory, error))?;
            continue;
        }
        let metadata =
            fs::symlink_metadata(&directory).map_err(|error| error_at(&directory, error))?;
        if is_link(&metadata) {
            return Err(format!(
                "{}: Directory changed into a link during cleanup",
                directory.display()
            ));
        }
        prepare_directory(&directory, &metadata).map_err(|error| error_at(&directory, error))?;
        pending.push((directory.clone(), true));
        for entry in fs::read_dir(&directory).map_err(|error| error_at(&directory, error))? {
            if Instant::now() > deadline || visited >= max_entries {
                return Err("Cleanup work limit reached; retry to continue".into());
            }
            visited += 1;
            let entry = entry.map_err(|error| error_at(&directory, error))?;
            let entry_path = entry.path();
            let metadata =
                fs::symlink_metadata(&entry_path).map_err(|error| error_at(&entry_path, error))?;
            if metadata.is_dir() && !is_link(&metadata) {
                pending.push((entry_path, false));
            } else {
                #[cfg(windows)]
                let removal = if metadata.is_dir() && is_link(&metadata) {
                    fs::remove_dir(&entry_path)
                } else {
                    fs::remove_file(&entry_path)
                };
                #[cfg(not(windows))]
                let removal = fs::remove_file(&entry_path);
                removal.map_err(|error| error_at(&entry_path, error))?;
            }
            if visited % 256 == 0 {
                std::thread::yield_now();
            }
        }
    }
    Ok(())
}

pub fn delete_orphan_instance_dirs(paths: Vec<String>) -> Result<CleanupResult, String> {
    let data = modules::account::get_data_dir()?;
    let before = fs2::available_space(&data).ok();
    let mut result = delete_selected(paths, cleanup_context)?;
    if let (Some(before), Ok(after)) = (before, fs2::available_space(&data)) {
        result.free_space_change_bytes = i64::try_from(i128::from(after) - i128::from(before)).ok();
    }
    Ok(result)
}

fn delete_selected(
    paths: Vec<String>,
    mut snapshot: impl FnMut() -> Result<CleanupContext, String>,
) -> Result<CleanupResult, String> {
    let _operation = CLEANUP_OPERATION
        .try_lock()
        .map_err(|_| "Instance storage cleanup is busy; please retry")?;
    modules::logger::log_info(&format!(
        "[Instance cleanup] Manual deletion started: requested={}",
        paths.len()
    ));
    let mut result = CleanupResult::default();
    let mut seen = HashSet::new();
    for requested in paths {
        if !seen.insert(requested.clone()) {
            continue;
        }
        let outcome = (|| -> Result<(), String> {
            // Expensive platform/process probing stays outside the short creation gate.
            let CleanupContext {
                data,
                roots,
                defaults,
                process_text,
                skipped_clients,
            } = snapshot()?;
            result.skipped_clients.extend(skipped_clients);
            let runtime_paths = process_paths(&process_text);
            let guard = INSTANCE_CREATION
                .try_write()
                .map_err(|_| "Instance creation or import is in progress; please retry")?;
            let registry_guard = modules::instance_registry::cleanup_gate(&data, true)?;
            let protection = collect_protection_with_runtime(
                &data,
                &roots,
                defaults,
                process_text,
                runtime_paths,
            )?;
            let candidates = candidate_paths(&roots, &protection, &data)?;
            let path = candidates
                .into_iter()
                .map(|(_, path)| path)
                .find(|path| path.to_string_lossy() == requested)
                .ok_or("Directory is no longer an unreferenced managed instance")?;
            let (quarantine, original) = if let Some(journal) = read_cleanup_journal(&path)? {
                (path.clone(), journal.original)
            } else {
                let quarantine = path
                    .parent()
                    .ok_or("Missing parent directory")?
                    .join(format!(".cleanup-{}", uuid::Uuid::new_v4()));
                let journal = serde_json::to_vec(&CleanupJournal {
                    original: path.clone(),
                })
                .map_err(|error| error.to_string())?;
                // Persist recovery metadata before the atomic rename. Interrupted or partial
                // removals remain discoverable and retryable on the next manual scan.
                use std::io::Write;
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(journal_path(&quarantine))
                    .map_err(|error| error.to_string())?;
                file.write_all(&journal)
                    .and_then(|_| file.sync_all())
                    .map_err(|error| error.to_string())?;
                fs::rename(&path, &quarantine)
                    .map_err(|e| format!("Cannot isolate directory: {}", e))?;
                (quarantine, path.clone())
            };
            // Resolve only the verified managed parent. Keep the journal's
            // original path and do not follow links inside the isolated tree.
            let managed_root = quarantine
                .parent()
                .ok_or("Missing parent directory")?
                .canonicalize()
                .map_err(|error| error.to_string())?;
            let cleanup_path = managed_root.join(quarantine.file_name().ok_or("Missing directory name")?);
            drop(registry_guard);
            drop(guard);
            if let Err(error) = remove_owned_runtime_directory(&cleanup_path) {
                // Keep the journal and surviving data together, so retries cannot lose track
                // of partially deleted directories or overwrite a newly created profile.
                return Err(format!(
                    "Delete failed: {}; remaining data: {}; original directory: {}",
                    error,
                    quarantine.display(),
                    original.display()
                ));
            }
            fs::remove_file(journal_path(&cleanup_path)).map_err(|error| {
                format!(
                    "Data deleted; cannot remove cleanup recovery record: {}",
                    error
                )
            })?;
            Ok(())
        })();
        match outcome {
            Ok(()) => result.deleted.push(requested),
            Err(error) => {
                modules::logger::log_warn(&format!(
                    "[Instance cleanup] Deletion failed: path={}, error={}",
                    requested, error
                ));
                result.failed.push(CleanupFailure {
                    path: requested,
                    error,
                });
            }
        }
        std::thread::yield_now();
    }
    modules::logger::log_info(&format!(
        "[Instance cleanup] Manual deletion completed: deleted={}, failed={}",
        result.deleted.len(),
        result.failed.len()
    ));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::{OsStr, OsString};
    #[cfg(unix)]
    use std::os::unix::fs::{symlink, PermissionsExt};

    // Both tests exercise the production nonblocking cleanup gate.
    static DELETIONS: Mutex<()> = Mutex::new(());

    fn context(data: &Path, platforms: &[&str]) -> CleanupContext {
        CleanupContext {
            data: data.to_path_buf(),
            roots: platforms
                .iter()
                .map(|platform| PlatformRoot {
                    platform: platform.to_string(),
                    root: data.join("instances").join(platform),
                })
                .collect(),
            defaults: Vec::new(),
            process_text: Vec::new(),
            skipped_clients: Default::default(),
        }
    }

    #[test]
    fn unreadable_workbuddy_only_skips_its_roots_and_rechecks_before_delete() {
        let _serial = DELETIONS.lock().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().canonicalize().unwrap();
        let codex = data.join("instances/codex");
        let blocked = data.join("instances/workbuddy/blocked");
        let registered = codex.join("registered-to-workbuddy");
        let referenced = codex.join("running");
        let free = codex.join("free");
        for path in [&blocked, &registered, &referenced, &free] {
            fs::create_dir_all(path).unwrap();
        }
        let registry = serde_json::json!({"instances":[{"userDataDir":registered}]});
        fs::write(data.join("workbuddy_instances.json"), registry.to_string()).unwrap();
        let snapshot = || {
            let mut state = context(&data, &["codex", "workbuddy"]);
            let env = OsString::from(format!("WORKSPACE={}", referenced.display()));
            for _ in 0..2 {
                state.record_process(
                    OsStr::new("WorkBuddy-app.exe"),
                    &[],
                    std::slice::from_ref(&env),
                    None,
                );
            }
            state
        };
        let preview = scan_snapshot(snapshot()).unwrap();
        assert_eq!(preview.skipped_clients, BTreeSet::from(["WorkBuddy"]));
        assert_eq!(preview.directories.len(), 1);
        assert_eq!(preview.directories[0].path, free.to_string_lossy());

        // The protected client can become unreadable after a successful preview.
        let earlier = scan_snapshot(context(&data, &["workbuddy"])).unwrap();
        assert!(earlier.skipped_clients.is_empty());
        assert_eq!(earlier.directories[0].path, blocked.to_string_lossy());
        let targets = [&blocked, &free].map(|path| path.to_string_lossy().into_owned());
        let result = delete_selected(targets.to_vec(), || Ok(snapshot())).unwrap();
        assert_eq!(result.skipped_clients, BTreeSet::from(["WorkBuddy"]));
        assert_eq!(result.failed.len(), 1);
        assert_eq!(result.failed[0].path, targets[0]);
        assert_eq!(result.deleted, [targets[1].clone()]);
        assert!(blocked.is_dir() && registered.is_dir() && referenced.is_dir());
        assert!(!free.exists());
    }

    #[test]
    fn shared_executable_names_exclude_all_related_roots_but_keep_searchable_clients() {
        let mut state = context(
            Path::new("data"),
            &[
                "codex",
                "codex-app-data",
                "antigravity",
                "antigravity-legacy",
                "codebuddy",
                "codebuddy_cn",
                "trae",
                "trae-cn",
                "trae-solo",
                "trae-solo-cn",
                "t3code",
                "workbuddy",
            ],
        );
        for name in [
            "Codex.exe",
            "Antigravity",
            "CodeBuddy",
            "Trae",
            "T3 Code",
            "other",
        ] {
            state.record_process(OsStr::new(name), &[], &[], None);
        }
        state.record_process(
            OsStr::new("WorkBuddy.exe"),
            &[OsString::from("app")],
            &[],
            None,
        );
        assert_eq!(state.roots.len(), 1);
        assert_eq!(state.roots[0].platform, "workbuddy");
        assert_eq!(state.skipped_clients.len(), 5);
    }

    #[cfg(unix)]
    #[test]
    fn deletes_read_only_runtime_in_new_and_previously_isolated_instances() {
        let _serial = DELETIONS.lock().unwrap();
        for linked_ancestor in [false, true] {
            check_read_only_runtime_deletion(linked_ancestor);
        }
    }

    #[cfg(unix)]
    fn check_read_only_runtime_deletion(linked_ancestor: bool) {
        let temp = tempfile::tempdir().unwrap();
        let test_root = temp.path().canonicalize().unwrap();
        let real = test_root.join("real");
        fs::create_dir(&real).unwrap();
        let base = if linked_ancestor {
            let link = test_root.join("alias");
            symlink(&real, &link).unwrap();
            link
        } else {
            real
        };
        let data = base.join("data");
        let managed = data.join("instances/codex-app-data");
        let fresh = managed.join("fresh");
        let original = managed.join("previous");
        let isolated = managed.join(format!(".cleanup-{}", uuid::Uuid::new_v4()));
        let journal = journal_path(&isolated);
        let runtime = "artifact-sessions/runtime-generations/generation-stale/runtime";
        for instance in [&fresh, &isolated] {
            let dir = instance.join(runtime);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("fixture"), b"runtime").unwrap();
        }
        fs::write(
            &journal,
            serde_json::to_vec(&CleanupJournal { original }).unwrap(),
        )
        .unwrap();
        let outside = test_root.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("keep"), b"outside").unwrap();
        fs::set_permissions(&outside, fs::Permissions::from_mode(0o500)).unwrap();
        let linked_root = data.join("instances/linked");
        symlink(&outside, &linked_root).unwrap();
        assert!(!can_scan_instance_root(&linked_root, &data).unwrap());
        symlink(&outside, isolated.join(runtime).join("external-link")).unwrap();
        for instance in [&fresh, &isolated] {
            let dir = instance.join(runtime);
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
            fs::set_permissions(dir.parent().unwrap(), fs::Permissions::from_mode(0o500)).unwrap();
        }

        let paths: Vec<_> = [&fresh, &isolated]
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        let result =
            delete_selected(paths.clone(), || Ok(context(&data, &["codex-app-data"]))).unwrap();

        let external_mode = fs::metadata(&outside).unwrap().permissions().mode() & 0o777;
        fs::set_permissions(&outside, fs::Permissions::from_mode(0o700)).unwrap();
        for entry in fs::read_dir(&managed).unwrap() {
            let dir = entry.unwrap().path().join(runtime);
            for leftover in [dir.parent().unwrap(), dir.as_path()] {
                if leftover.is_dir() {
                    fs::set_permissions(leftover, fs::Permissions::from_mode(0o700)).unwrap();
                }
            }
        }

        assert!(result.failed.is_empty(), "{:?}", result.failed);
        assert_eq!(result.deleted, paths);
        assert!(fs::read_dir(&managed).unwrap().next().is_none());
        assert_eq!(external_mode, 0o500);
        assert_eq!(fs::read(outside.join("keep")).unwrap(), b"outside");
    }
}
