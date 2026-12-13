//! Skills 目录的跨客户端扫描、同步与删除。
//!
//! 技能以 `<skillsDir>/<skillId>/SKILL.md` 的形式存在。同步时会按物理目录去重，
//! 避免多个 Codex 实例共用同一软链接目录时重复写入；写入过程使用临时目录替换，
//! 并且跳过符号链接与 `.DS_Store`，防止循环引用和无关文件污染。

use std::collections::{BTreeMap, BTreeSet, HashMap};
#[path = "skill_index.rs"]
mod index;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::library::{self, ExtensionKind, ExtensionLibrary, TargetSyncError, SOURCE_ID};

use crate::modules::client_extensions::ExtensionClientTarget;
#[path = "skill_sources.rs"]
mod sources;
use sources::discover_targets;

/// 内置技能 ID。
pub const BUILTIN_SKILL_ID: &str = "cockpit-local";

const MAX_SKILL_BYTES: u64 = 20 * 1024 * 1024;
const BUILTIN_SKILL_MD: &str = include_str!("../../../../skills/cockpit-local/SKILL.md");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillTargetPlacement {
    pub target_id: String,
    pub skill_path: String,
    pub is_shared_link: bool,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherited_from: Option<String>,
    pub file_count: usize,
    pub content_hash: String,
    pub matches_canonical: bool,
    #[serde(default)]
    pub pending_update: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedSkillEntry {
    pub skill_id: String,
    pub name: String,
    pub description: String,
    pub is_builtin: bool,
    #[serde(default)]
    pub in_library: bool,
    pub has_variant_conflict: bool,
    pub canonical_source_target_id: Option<String>,
    pub placements: Vec<SkillTargetPlacement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsSnapshot {
    pub targets: Vec<ExtensionClientTarget>,
    pub entries: Vec<UnifiedSkillEntry>,
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sync_errors: Vec<TargetSyncError>,
    /// Only destinations written by this operation. Reads and library-only saves leave it empty.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub changed_target_ids: BTreeSet<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillDetail {
    pub skill_id: String,
    pub source_target_id: Option<String>,
    pub skill_md_content: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSkillRequest {
    pub skill_id: String,
    pub source_target_id: Option<String>,
    pub target_ids: Vec<String>,
    #[serde(default)]
    pub install_only: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveSkillTargetsRequest {
    pub skill_id: String,
    pub target_ids: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ScannedSkill {
    pub skill_id: String,
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub file_count: usize,
    pub content_hash: String,
}

struct SkillAggregate {
    skill_id: String,
    name: String,
    description: String,
    placements: Vec<(SkillTargetPlacement, String)>,
}

enum SkillSourceKind {
    Embedded(String),
    Directory(PathBuf),
}

impl SkillSourceKind {
    fn directory_path(&self) -> Option<&Path> {
        match self {
            SkillSourceKind::Directory(path) => Some(path),
            SkillSourceKind::Embedded(_) => None,
        }
    }
}

// ---------------------------------------------------------------------------
// 校验
// ---------------------------------------------------------------------------

fn validate_skill_id(skill_id: &str) -> Result<(), String> {
    if skill_id.is_empty() || skill_id.trim().is_empty() {
        return Err("技能 ID 不能为空".to_string());
    }
    if skill_id != skill_id.trim() {
        return Err("技能 ID 不能包含首尾空白".to_string());
    }
    if skill_id == "." || skill_id == ".." {
        return Err("技能 ID 不能是 . 或 ..".to_string());
    }
    if skill_id.starts_with('.') {
        return Err("技能 ID 不能以 . 开头".to_string());
    }
    if skill_id.contains('/')
        || skill_id.contains('\\')
        || skill_id.contains(':')
        || skill_id.contains('\u{0}')
    {
        return Err("技能 ID 不能包含路径分隔符".to_string());
    }
    if skill_id.chars().any(char::is_control) {
        return Err("技能 ID 不能包含控制字符".to_string());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 扫描与解析
// ---------------------------------------------------------------------------

fn find_skill_md(skill_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(skill_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.eq_ignore_ascii_case("skill.md") {
            let path = entry.path();
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

fn scan_skills_dir(dir: &Path, warnings: &mut Vec<String>) -> Vec<ScannedSkill> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            warnings.push(format!("{}: {e}", dir.display()));
            return Vec::new();
        }
    };
    let mut results = Vec::new();
    for (i, entry) in entries.enumerate() {
        if i % 32 == 31 {
            std::thread::yield_now();
        }
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                warnings.push(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') || !path.is_dir() {
            continue;
        }
        match index::scan_one(&path) {
            Ok(Some(skill)) => results.push(skill),
            Err(e) => warnings.push(e),
            Ok(None) => {}
        }
    }
    results.sort_unstable_by(|a, b| a.skill_id.cmp(&b.skill_id));
    results
}

fn split_frontmatter(content: &str) -> (Option<String>, String) {
    let normalized = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut lines = normalized.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return (None, normalized.to_string());
    };
    if first.trim() != "---" {
        return (None, normalized.to_string());
    }
    let mut frontmatter = String::new();
    let mut body = String::new();
    let mut inside = true;
    for line in lines {
        if inside {
            if line.trim() == "---" {
                inside = false;
                continue;
            }
            frontmatter.push_str(line);
        } else {
            body.push_str(line);
        }
    }
    if inside {
        // 未闭合的 frontmatter 视为普通正文，避免误判。
        return (None, normalized.to_string());
    }
    (Some(frontmatter), body)
}

fn parse_frontmatter_fields(frontmatter: &str) -> (Option<String>, Option<String>) {
    let lines: Vec<&str> = frontmatter.lines().collect();
    let mut name = None;
    let mut description = None;
    let mut index = 0;
    while index < lines.len() {
        let raw = lines[index];
        if raw.trim().is_empty() || raw.starts_with(' ') || raw.starts_with('\t') {
            index += 1;
            continue;
        }
        let Some((key, value)) = raw.split_once(':') else {
            index += 1;
            continue;
        };
        let key = key.trim();
        if !key.eq_ignore_ascii_case("name") && !key.eq_ignore_ascii_case("description") {
            index += 1;
            continue;
        }
        let mut value = value.trim().to_string();
        if value.is_empty() {
            let mut parts = Vec::new();
            let mut cursor = index + 1;
            while cursor < lines.len() {
                let line = lines[cursor];
                if line.starts_with(' ') || line.starts_with('\t') {
                    if !line.trim().is_empty() {
                        parts.push(line.trim().to_string());
                    }
                    cursor += 1;
                } else if line.trim().is_empty() {
                    cursor += 1;
                } else {
                    break;
                }
            }
            value = parts.join(" ");
            index = cursor;
        } else {
            index += 1;
        }
        let value = unquote(&value);
        if key.eq_ignore_ascii_case("name") {
            name = Some(value);
        } else {
            description = Some(value);
        }
    }
    (name, description)
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2 {
        let bytes = value.as_bytes();
        let first = bytes[0];
        let last = bytes[value.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return value[1..value.len() - 1].to_string();
        }
    }
    value.to_string()
}

fn fallback_description(body: &str) -> String {
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') || trimmed.starts_with("<!--") {
            continue;
        }
        return truncate_chars(trimmed, 200);
    }
    String::new()
}

fn truncate_chars(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.to_string()
    } else {
        value.chars().take(max).collect()
    }
}

fn builtin_skill_hash() -> (usize, String) {
    let content = BUILTIN_SKILL_MD.as_bytes();
    let mut hasher = Sha256::new();
    hasher.update(b"SKILL.md");
    hasher.update([0u8]);
    hasher.update((content.len() as u64).to_le_bytes());
    hasher.update(content);
    (1, format!("{:x}", hasher.finalize()))
}

fn builtin_skill_meta() -> (String, String) {
    let (frontmatter, body) = split_frontmatter(BUILTIN_SKILL_MD);
    let (name, description) = match frontmatter.as_deref() {
        Some(frontmatter) => parse_frontmatter_fields(frontmatter),
        None => (None, None),
    };
    let name = name
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| BUILTIN_SKILL_ID.to_string());
    let description = description
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| fallback_description(&body));
    (name, description)
}

// ---------------------------------------------------------------------------
// 快照
// ---------------------------------------------------------------------------

pub fn build_snapshot() -> Result<SkillsSnapshot, String> {
    let (targets, warnings) = discover_targets();
    rebuild_snapshot(targets, warnings)
}

fn rebuild_snapshot(
    mut targets: Vec<ExtensionClientTarget>,
    mut warnings: Vec<String>,
) -> Result<SkillsSnapshot, String> {
    let mut entries = collect_skill_entries(&mut targets, &mut warnings);
    let library = ExtensionLibrary::load()?;
    let library_skills = scan_skills_dir(&library::skills_dir()?, &mut warnings);
    merge_library(&mut entries, library_skills, &library);
    apply_visibility(&mut entries, &targets, &mut warnings);
    Ok(SkillsSnapshot {
        targets,
        entries,
        warnings,
        sync_errors: Vec::new(),
        changed_target_ids: BTreeSet::new(),
    })
}

fn merge_library(
    entries: &mut Vec<UnifiedSkillEntry>,
    library_skills: Vec<ScannedSkill>,
    library: &ExtensionLibrary,
) {
    let existing: HashMap<_, _> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.skill_id.clone(), i))
        .collect();
    for skill in library_skills {
        if skill.skill_id == BUILTIN_SKILL_ID {
            continue;
        }
        if let Some(entry) = existing
            .get(&skill.skill_id)
            .and_then(|i| entries.get_mut(*i))
        {
            entry.in_library = true;
            entry.name = skill.name;
            entry.description = skill.description;
            entry.canonical_source_target_id = Some(SOURCE_ID.to_owned());
            for placement in &mut entry.placements {
                placement.matches_canonical = placement.content_hash == skill.content_hash;
                placement.pending_update = library.is_pending(
                    ExtensionKind::Skill,
                    &skill.skill_id,
                    &placement.target_id,
                    &placement.content_hash,
                    &skill.content_hash,
                );
            }
            entry.has_variant_conflict = entry
                .placements
                .iter()
                .any(|placement| !placement.matches_canonical && !placement.pending_update);
        } else {
            entries.push(UnifiedSkillEntry {
                skill_id: skill.skill_id,
                name: skill.name,
                description: skill.description,
                is_builtin: false,
                in_library: true,
                has_variant_conflict: false,
                canonical_source_target_id: Some(SOURCE_ID.to_owned()),
                placements: Vec::new(),
            });
        }
    }
}

/// A shared directory can expose a skill to clients that do not have a local
/// copy. Keep its actual source so preview and removal never point to a missing
/// local path. Visibility here is file based, not a claim about a live session.
fn apply_visibility(
    entries: &mut [UnifiedSkillEntry],
    targets: &[ExtensionClientTarget],
    warnings: &mut Vec<String>,
) {
    let mut policies = HashMap::new();
    for target in targets.iter().filter(|t| t.detected && t.supports_skills) {
        match visibility_policy(target) {
            Ok(Some(p)) => {
                policies.insert(target.target_id.as_str(), p);
            }
            Ok(None) => {}
            Err(e) => warnings.push(format!("{}: {e}", target.display_name)),
        }
    }
    for entry in entries {
        if let Some(common) = entry
            .placements
            .iter()
            .find(|p| p.target_id == "agents")
            .cloned()
        {
            let present: std::collections::HashSet<_> = entry
                .placements
                .iter()
                .map(|p| p.target_id.clone())
                .collect();
            for client in targets
                .iter()
                .filter(|t| t.detected && t.reads_agent_skills && !present.contains(&t.target_id))
            {
                entry.placements.push(SkillTargetPlacement {
                    target_id: client.target_id.clone(),
                    inherited_from: Some(common.target_id.clone()),
                    is_shared_link: true,
                    ..common.clone()
                });
            }
        }
        for site in &mut entry.placements {
            if let Some(policy) = policies.get(site.target_id.as_str()) {
                site.disabled =
                    policy.disabled(&entry.name, &entry.skill_id, Path::new(&site.skill_path));
            }
        }
    }
}

#[derive(Default)]
struct VisibilityPolicy {
    names: HashMap<String, (usize, bool)>,
    paths: HashMap<PathBuf, (usize, bool)>,
}
impl VisibilityPolicy {
    fn disabled(&self, name: &str, id: &str, dir: &Path) -> bool {
        let md = dir.join("SKILL.md");
        [
            self.names.get(name),
            self.names.get(id),
            self.paths.get(dir),
            self.paths.get(&md),
        ]
        .into_iter()
        .flatten()
        .max_by_key(|(n, _)| n)
        .is_some_and(|(_, disabled)| *disabled)
    }
}

fn visibility_policy(target: &ExtensionClientTarget) -> Result<Option<VisibilityPolicy>, String> {
    let Some(path) = target.mcp_config_path.as_deref().map(Path::new) else {
        return Ok(None);
    };
    let mut policy = VisibilityPolicy::default();
    match target.platform_key.as_str() {
        "codex" => {
            let file = super::config_file::Source::load(path)?;
            let doc = file
                .text()
                .parse::<toml_edit::Document>()
                .map_err(|e| e.message().to_owned())?;
            if let Some(rules) = doc
                .get("skills")
                .and_then(|s| s.get("config"))
                .and_then(|v| v.as_array_of_tables())
            {
                for (order, entry) in rules.iter().enumerate() {
                    let disabled = entry.get("enabled").and_then(|x| x.as_bool()) == Some(false);
                    if let Some(p) = entry.get("path").and_then(|x| x.as_str()) {
                        let p = PathBuf::from(p);
                        let path = p.canonicalize().unwrap_or(p);
                        policy.paths.insert(path, (order, disabled));
                    } else if let Some(n) = entry.get("name").and_then(|x| x.as_str()) {
                        policy.names.insert(n.to_owned(), (order, disabled));
                    }
                }
            }
        }
        "qoder" | "qoder_cn" | "gemini_cli" => {
            let doc = super::config_file::JsonFile::load(path, true)?.value;
            if let Some(disabled) = doc.pointer("/skills/disabled").and_then(|v| v.as_array()) {
                for name in disabled.iter().filter_map(|v| v.as_str()) {
                    policy.names.insert(name.to_owned(), (0, true));
                }
            }
            if let Some(flags) = doc.get("skillOverrides").and_then(|v| v.as_object()) {
                for (name, flag) in flags {
                    if flag == "off" {
                        policy.names.insert(name.clone(), (1, true));
                    }
                }
            }
        }
        _ => return Ok(None),
    }
    Ok(Some(policy))
}

pub(crate) fn collect_skill_entries(
    targets: &mut [ExtensionClientTarget],
    warnings: &mut Vec<String>,
) -> Vec<UnifiedSkillEntry> {
    let mut cache: HashMap<String, Vec<ScannedSkill>> = HashMap::new();
    let mut aggregates: BTreeMap<String, SkillAggregate> = BTreeMap::new();
    let mut read_errors = HashMap::new();

    for target in targets {
        if !target.supports_skills {
            continue;
        }
        let (Some(configured_dir), Some(resolved_dir)) = (
            target.skills_dir_path.as_ref(),
            target.resolved_skills_dir_path.as_ref(),
        ) else {
            continue;
        };
        let resolved = PathBuf::from(resolved_dir);
        let scanned = if let Some(cached) = cache.get(resolved_dir.as_str()) {
            cached.clone()
        } else {
            let before = warnings.len();
            let scanned = scan_skills_dir(&resolved, warnings);
            if warnings.len() > before && fs::read_dir(&resolved).is_err() {
                read_errors.insert(resolved_dir.clone(), warnings[before..].join("\n"));
            }
            cache.insert(resolved_dir.to_string(), scanned.clone());
            scanned
        };
        target.read_error = read_errors.get(resolved_dir).cloned();
        let is_shared_link = resolved_dir != configured_dir;
        if !scanned.is_empty()
            && !matches!(
                target.platform_key.as_str(),
                "vscode" | "zed" | "trae" | "trae_cn" | "trae_solo" | "trae_solo_cn"
            )
        {
            target.detected = true;
        }
        if !scanned.is_empty() && !target.detected {
            continue;
        }
        for skill in scanned {
            let placement = SkillTargetPlacement {
                target_id: target.target_id.clone(),
                skill_path: skill.path.to_string_lossy().into_owned(),
                is_shared_link: is_shared_link || skill.path.is_symlink(),
                inherited_from: None,
                disabled: false,
                file_count: skill.file_count,
                content_hash: skill.content_hash.clone(),
                matches_canonical: true,
                pending_update: false,
            };
            let aggregate =
                aggregates
                    .entry(skill.skill_id.clone())
                    .or_insert_with(|| SkillAggregate {
                        skill_id: skill.skill_id,
                        name: skill.name,
                        description: skill.description,
                        placements: Vec::new(),
                    });
            aggregate.placements.push((placement, skill.content_hash));
        }
    }

    let (builtin_name, builtin_description) = builtin_skill_meta();
    let (_, builtin_hash) = builtin_skill_hash();

    let mut builtin_placements = Vec::new();
    if let Some(aggregate) = aggregates.remove(BUILTIN_SKILL_ID) {
        for (mut placement, hash) in aggregate.placements {
            placement.matches_canonical = hash == builtin_hash;
            builtin_placements.push(placement);
        }
    }
    let builtin_conflict = builtin_placements
        .iter()
        .any(|placement| !placement.matches_canonical);

    let mut entries = vec![UnifiedSkillEntry {
        skill_id: BUILTIN_SKILL_ID.to_string(),
        name: builtin_name,
        description: builtin_description,
        is_builtin: true,
        in_library: true,
        has_variant_conflict: builtin_conflict,
        canonical_source_target_id: None,
        placements: builtin_placements,
    }];

    for aggregate in aggregates.into_values() {
        let canonical_hash = aggregate.placements[0].1.clone();
        let canonical_target = aggregate.placements[0].0.target_id.clone();
        let mut placements = Vec::new();
        for (mut placement, hash) in aggregate.placements {
            placement.matches_canonical = hash == canonical_hash;
            placements.push(placement);
        }
        let conflict = placements
            .iter()
            .any(|placement| !placement.matches_canonical);
        entries.push(UnifiedSkillEntry {
            skill_id: aggregate.skill_id,
            name: aggregate.name,
            description: aggregate.description,
            is_builtin: false,
            in_library: false,
            has_variant_conflict: conflict,
            canonical_source_target_id: Some(canonical_target),
            placements,
        });
    }

    entries
}

// ---------------------------------------------------------------------------
// 详情
// ---------------------------------------------------------------------------

pub fn skill_detail(
    skill_id: String,
    source_target_id: Option<String>,
) -> Result<SkillDetail, String> {
    if source_target_id.as_deref() == Some(SOURCE_ID) {
        validate_skill_id(&skill_id)?;
        let dir = library::skills_dir()?.join(&skill_id);
        return read_skill_detail(&skill_id, SOURCE_ID, &dir);
    }
    let (targets, _warnings) = discover_targets();
    skill_detail_for_targets(&skill_id, source_target_id.as_deref(), &targets)
}

pub(crate) fn skill_detail_for_targets(
    skill_id: &str,
    source_target_id: Option<&str>,
    targets: &[ExtensionClientTarget],
) -> Result<SkillDetail, String> {
    validate_skill_id(skill_id)?;
    if skill_id == BUILTIN_SKILL_ID && source_target_id.is_none() {
        return Ok(SkillDetail {
            skill_id: skill_id.to_string(),
            source_target_id: None,
            skill_md_content: BUILTIN_SKILL_MD.to_string(),
            files: vec!["SKILL.md".to_string()],
        });
    }
    let Some(source_target_id) = source_target_id else {
        return Err("读取非内置技能详情时必须指定来源客户端".to_string());
    };
    let Some(target) = targets
        .iter()
        .find(|target| target.target_id == source_target_id)
    else {
        return Err(format!("未找到客户端：{source_target_id}"));
    };
    let Some(resolved_dir) = target.resolved_skills_dir_path.as_ref() else {
        return Err(format!("{} 未解析到 Skills 目录", target.display_name));
    };
    let skill_dir = Path::new(resolved_dir).join(skill_id);
    if !skill_dir.is_dir() {
        return Err(format!("{} 未安装技能 {skill_id}", target.display_name));
    }
    read_skill_detail(skill_id, source_target_id, &skill_dir)
}

fn read_skill_detail(
    skill_id: &str,
    source_target_id: &str,
    skill_dir: &Path,
) -> Result<SkillDetail, String> {
    let skill_md_path =
        find_skill_md(skill_dir).ok_or_else(|| format!("技能 {skill_id} 缺少 SKILL.md"))?;
    let content = index::read_document(&skill_md_path)?;
    let files = index::list(skill_dir)?;
    Ok(SkillDetail {
        skill_id: skill_id.to_string(),
        source_target_id: Some(source_target_id.to_string()),
        skill_md_content: content,
        files,
    })
}

// ---------------------------------------------------------------------------
// 同步与删除
// ---------------------------------------------------------------------------

pub fn sync_skill(requests: Vec<SyncSkillRequest>) -> Result<SkillsSnapshot, String> {
    let (targets, mut warnings) = discover_targets();
    let mut errors = Vec::new();
    let mut changed = BTreeSet::new();
    for request in requests {
        match sync_skill_to_targets(&request, &targets, &mut warnings, &mut changed) {
            Ok(failures) => errors.extend(failures.into_iter().map(|mut e| {
                e.message = format!("{}: {}", request.skill_id, e.message);
                e
            })),
            Err(e) => errors.push(TargetSyncError {
                target_id: request.skill_id,
                message: e,
            }),
        }
    }
    let mut snapshot = rebuild_snapshot(targets, warnings)?;
    snapshot.sync_errors = errors;
    snapshot.changed_target_ids = changed;
    Ok(snapshot)
}

fn skill_destination(target: &ExtensionClientTarget, skill_id: &str) -> Option<PathBuf> {
    if !target.supports_skills || target.skills_read_only {
        return None;
    }
    let root = target.resolved_skills_dir_path.as_deref()?;
    Some(Path::new(root).join(skill_id))
}

pub(crate) fn sync_skill_to_targets(
    request: &SyncSkillRequest,
    targets: &[ExtensionClientTarget],
    warnings: &mut Vec<String>,
    changed: &mut BTreeSet<String>,
) -> Result<Vec<TargetSyncError>, String> {
    validate_skill_id(&request.skill_id)?;
    let source = resolve_sync_source(request, targets)?;
    let from_library = request.source_target_id.as_deref() == Some(SOURCE_ID);
    let mut installed = std::collections::HashSet::new();
    let mut errors = Vec::new();
    let mut fingerprint = None;
    for id in &request.target_ids {
        let result = targets
            .iter()
            .find(|t| &t.target_id == id)
            .and_then(|target| skill_destination(target, &request.skill_id))
            .ok_or_else(|| format!("{id}: Skills path"))
            .and_then(|destination| {
                if installed.contains(&destination) {
                    return Ok(());
                }
                if source
                    .directory_path()
                    .is_some_and(|path| paths_equivalent(path, &destination))
                {
                    warnings.push(format!("{id} 已是源技能目录，跳过写入"));
                    return Ok(());
                }
                if request.install_only && find_skill_md(&destination).is_some() {
                    return Ok(());
                }
                let hash = install_skill(
                    &source,
                    &destination,
                    &request.skill_id,
                    !request.install_only,
                )?;
                changed.insert(id.clone());
                fingerprint = Some(hash);
                installed.insert(destination);
                Ok(())
            });
        if let Err(message) = result {
            errors.push(TargetSyncError {
                target_id: id.clone(),
                message,
            });
        }
    }
    if let Some(fingerprint) = fingerprint.filter(|_| from_library) {
        super::with_extension_write_lock(|| {
            let mut library = ExtensionLibrary::load()?;
            for t in targets {
                if skill_destination(t, &request.skill_id)
                    .is_some_and(|dest| installed.contains(&dest))
                {
                    library.record(
                        ExtensionKind::Skill,
                        &request.skill_id,
                        &t.target_id,
                        &fingerprint,
                    );
                }
            }
            library.save()
        })?;
    }
    Ok(errors)
}

fn resolve_sync_source(
    request: &SyncSkillRequest,
    targets: &[ExtensionClientTarget],
) -> Result<SkillSourceKind, String> {
    if request.source_target_id.as_deref() == Some(SOURCE_ID) {
        let source = library::skills_dir()?.join(&request.skill_id);
        if find_skill_md(&source).is_none() {
            return Err("技能已从 Cockpit 库移除".to_owned());
        }
        return Ok(SkillSourceKind::Directory(source));
    }
    if let Some(source_target_id) = request.source_target_id.as_deref() {
        let Some(target) = targets
            .iter()
            .find(|target| target.target_id == source_target_id)
        else {
            return Err(format!("未找到来源客户端：{source_target_id}"));
        };
        if !target.supports_skills {
            return Err(format!("{} 不支持 Skills", target.display_name));
        }
        let resolved = target
            .resolved_skills_dir_path
            .as_ref()
            .or(target.skills_dir_path.as_ref());
        let Some(resolved) = resolved else {
            return Err(format!("{} 未解析到 Skills 目录", target.display_name));
        };
        let source_path = Path::new(resolved).join(&request.skill_id);
        if find_skill_md(&source_path).is_some() {
            return Ok(SkillSourceKind::Directory(source_path));
        }
        return Err(format!("来源客户端缺少技能 {}", request.skill_id));
    }
    if request.skill_id == BUILTIN_SKILL_ID {
        return Ok(SkillSourceKind::Embedded(BUILTIN_SKILL_MD.to_string()));
    }
    Err("同步非内置技能时必须指定 sourceTargetId".to_string())
}

/// Stage the full tree outside the library lock. A “+” action never replaces a
/// concurrently created directory; only a sync with explicit overwrite can do so.
fn install_skill(
    source: &SkillSourceKind,
    destination: &Path,
    skill_id: &str,
    replace: bool,
) -> Result<String, String> {
    let parent = destination.parent().ok_or("Skills path")?;
    let existing = if destination.symlink_metadata().is_ok() {
        if !replace {
            return Err(format!("{skill_id}: already installed"));
        }
        Some(
            index::scan_one(destination)?
                .ok_or_else(|| format!("{}: missing SKILL.md", destination.display()))?
                .content_hash,
        )
    } else {
        None
    };
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let staging = tempfile::Builder::new()
        .prefix(".cockpit-skill-")
        .tempdir_in(parent)
        .map_err(|e| e.to_string())?;
    let next = staging.path().join("next");
    fs::create_dir(&next).map_err(|e| e.to_string())?;
    match source {
        SkillSourceKind::Embedded(text) => {
            fs::write(next.join("SKILL.md"), text).map_err(|e| e.to_string())?
        }
        SkillSourceKind::Directory(path) => {
            let root = path.canonicalize().map_err(|e| e.to_string())?;
            if next
                .canonicalize()
                .map_err(|e| e.to_string())?
                .starts_with(&root)
            {
                return Err(format!("{}: recursive copy", root.display()));
            }
            copy_skill_tree(&root, &next)?;
        }
    }
    let hash = index::scan_one(&next)?.ok_or("SKILL.md")?.content_hash;
    if let Some(path) = source.directory_path() {
        let current = index::scan_one(path)?.ok_or("SKILL.md")?;
        if current.content_hash != hash {
            return Err(format!("{skill_id}: source changed"));
        }
    }
    // Serialize only this destination. A newly created or changed destination
    // must survive if another writer finishes while we are copying resources.
    let backup = staging.path().join("previous");
    crate::modules::atomic_write::with_path_write_lock(destination, || {
        if destination.symlink_metadata().is_ok() {
            let now = index::scan_one(destination)?
                .ok_or("SKILL.md")?
                .content_hash;
            if existing.as_ref() != Some(&now) {
                return Err(format!("{skill_id}: destination changed"));
            }
            fs::rename(destination, &backup).map_err(|e| e.to_string())?;
        } else if existing.is_some() {
            return Err(format!("{skill_id}: destination removed"));
        }
        if let Err(e) = fs::rename(&next, destination) {
            if existing.is_some() {
                if let Err(rollback) = fs::rename(&backup, destination) {
                    let preserved = staging.keep();
                    return Err(format!("{e}; {rollback}: {}", preserved.display()));
                }
            }
            return Err(e.to_string());
        }
        Ok(())
    })?;
    Ok(hash)
}

fn copy_skill_tree(root: &Path, dest: &Path) -> Result<(), String> {
    let mut stack = vec![(root.to_owned(), dest.to_owned())];
    while let Some((from, to)) = stack.pop() {
        for child in fs::read_dir(&from).map_err(|e| format!("{}: {e}", from.display()))? {
            let entry = child.map_err(|e| e.to_string())?;
            let ty = entry.file_type().map_err(|e| e.to_string())?;
            if entry.file_name() == ".DS_Store" || ty.is_symlink() {
                continue;
            }
            let path = to.join(entry.file_name());
            if ty.is_dir() {
                fs::create_dir(&path).map_err(|e| e.to_string())?;
                stack.push((entry.path(), path));
            } else if ty.is_file() {
                fs::copy(entry.path(), path).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

fn remove_skill_dir(destination: &Path) -> Result<(), String> {
    let parent = destination.parent().ok_or("SKILL.md")?;
    // Move only the selected directory entry. For a top-level link this
    // unlinks that placement and never deletes the linked source.
    let staging = tempfile::Builder::new()
        .prefix(".cockpit-remove-")
        .tempdir_in(parent)
        .map_err(|e| e.to_string())?;
    crate::modules::atomic_write::with_path_write_lock(destination, || {
        if find_skill_md(destination).is_none() {
            return Err(format!("{}: missing SKILL.md", destination.display()));
        }
        fs::rename(destination, staging.path().join("removed")).map_err(|e| e.to_string())
    })?;
    staging.close().map_err(|e| e.to_string())
}

fn paths_equivalent(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

fn remove_skill_from_targets(
    request: &RemoveSkillTargetsRequest,
    targets: &[ExtensionClientTarget],
    changed: &mut BTreeSet<String>,
) -> Result<Vec<TargetSyncError>, String> {
    validate_skill_id(&request.skill_id)?;
    let mut done = std::collections::HashSet::new();
    let mut errors = vec![];
    for id in &request.target_ids {
        let removal = targets
            .iter()
            .find(|t| &t.target_id == id)
            .and_then(|target| skill_destination(target, &request.skill_id))
            .ok_or_else(|| format!("{id}: Skills path"))
            .and_then(|destination| {
                if !done.insert(destination.clone()) {
                    return Ok(());
                }
                remove_skill_dir(&destination)?;
                changed.insert(id.clone());
                Ok(())
            });
        if let Err(message) = removal {
            errors.push(TargetSyncError {
                target_id: id.clone(),
                message,
            });
        }
    }
    Ok(errors)
}

pub fn remove_skill(request: RemoveSkillTargetsRequest) -> Result<SkillsSnapshot, String> {
    let (targets, warnings) = discover_targets();
    let mut changed = BTreeSet::new();
    let errors = remove_skill_from_targets(&request, &targets, &mut changed)?;
    let mut snapshot = rebuild_snapshot(targets, warnings)?;
    snapshot.sync_errors = errors;
    snapshot.changed_target_ids = changed;
    Ok(snapshot)
}

pub fn import_skill_from_target(
    skill_id: String,
    source_target_id: String,
) -> Result<SkillsSnapshot, String> {
    validate_library_skill_id(&skill_id)?;
    let (targets, _) = discover_targets();
    let source = resolve_sync_source(
        &SyncSkillRequest {
            install_only: true,
            skill_id: skill_id.clone(),
            source_target_id: Some(source_target_id),
            target_ids: vec![],
        },
        &targets,
    )?;
    install_skill(
        &source,
        &library::skills_dir()?.join(&skill_id),
        &skill_id,
        false,
    )?;
    build_snapshot()
}

pub fn remove_library_skill(skill_id: &str) -> Result<SkillsSnapshot, String> {
    validate_library_skill_id(skill_id)?;
    remove_skill_dir(&library::skills_dir()?.join(skill_id))?;
    super::with_extension_write_lock(|| {
        let mut library = ExtensionLibrary::load()?;
        library.remove_entry(ExtensionKind::Skill, skill_id);
        library.save()
    })?;
    build_snapshot()
}

fn validate_library_skill_id(skill_id: &str) -> Result<(), String> {
    validate_skill_id(skill_id)?;
    if skill_id == BUILTIN_SKILL_ID {
        return Err("内置技能由 Cockpit 管理".to_owned());
    }
    Ok(())
}

pub fn import_skill_directory(path: &Path) -> Result<SkillsSnapshot, String> {
    let id = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("SKILL.md")?;
    validate_library_skill_id(id)?;
    if find_skill_md(path).is_none() {
        return Err(format!("{}: missing SKILL.md", path.display()));
    }
    install_skill(
        &SkillSourceKind::Directory(path.to_owned()),
        &library::skills_dir()?.join(id),
        id,
        false,
    )?;
    build_snapshot()
}

pub fn import_skill_zip(path: &Path) -> Result<SkillsSnapshot, String> {
    let staging = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (id, source) = extract_skill_zip(path, staging.path())?;
    install_skill(
        &SkillSourceKind::Directory(source),
        &library::skills_dir()?.join(&id),
        &id,
        false,
    )?;
    build_snapshot()
}

fn extract_skill_zip(path: &Path, staging: &Path) -> Result<(String, PathBuf), String> {
    extract_selected_zip(path, staging, None)
}

pub(super) fn extract_selected_zip(
    path: &Path,
    staging: &Path,
    selection: Option<(&str, &str)>,
) -> Result<(String, PathBuf), String> {
    if let Some((_, name)) = selection {
        validate_library_skill_id(name)?;
    }
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
    let mut total = 0;
    let mut roots = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let mut relative = entry.enclosed_name().ok_or("ZIP 包含无效路径")?;
        if entry.name().contains(['\\', ':'])
            || relative
                .components()
                .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err("ZIP 包含无效路径".into());
        }
        if let Some((folder, name)) = selection {
            // codeload adds the repository name (with a revision) as the first directory.
            let tail = relative.components().skip(1).collect::<PathBuf>();
            let Ok(child) = tail.strip_prefix(folder) else {
                continue;
            };
            if child.as_os_str().is_empty() {
                continue;
            }
            relative = Path::new(name).join(child);
        }
        if relative.starts_with("__MACOSX")
            || relative.file_name().is_some_and(|name| name == ".DS_Store")
        {
            continue;
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err("技能 ZIP 包含符号链接".to_owned());
        }
        let destination = staging.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(destination).map_err(|error| error.to_string())?;
            continue;
        }
        fs::create_dir_all(destination.parent().ok_or("ZIP 路径无效")?)
            .map_err(|error| error.to_string())?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0) {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o700);
        }
        let mut output = options
            .open(&destination)
            .map_err(|error| error.to_string())?;
        total += io::copy(
            &mut (&mut entry).take(MAX_SKILL_BYTES - total + 1),
            &mut output,
        )
        .map_err(|error| error.to_string())?;
        if total > MAX_SKILL_BYTES {
            return Err("技能 ZIP 解压内容超过 20 MiB".to_owned());
        }
        if relative
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("SKILL.md"))
        {
            roots.push(destination.parent().ok_or("ZIP 路径无效")?.to_path_buf());
        }
    }
    let [source] = roots.as_slice() else {
        return Err("ZIP 必须包含一个技能目录和一份 SKILL.md".to_owned());
    };
    let name = if source == staging {
        path.file_stem()
    } else {
        source.file_name()
    };
    let skill_id = name
        .and_then(|name| name.to_str())
        .ok_or("无法读取技能目录名")?;
    validate_library_skill_id(skill_id)?;
    Ok((skill_id.to_owned(), source.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::client_extensions::{
        discover_targets_with_instance_roots, CodexInstanceRoot,
    };

    #[test]
    fn library_zip_copies_the_skill_and_its_resources_without_any_targets() {
        use std::io::Write;
        let temp = tempfile::tempdir().unwrap();
        let zip_path = temp.path().join("bundle.zip");
        let mut archive = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        archive
            .start_file("project-helper/SKILL.md", options)
            .unwrap();
        archive.write_all(b"# Project helper").unwrap();
        archive
            .start_file("project-helper/references/example.txt", options)
            .unwrap();
        archive.write_all(b"fixture payload").unwrap();
        archive.finish().unwrap();

        let stage = temp.path().join("stage");
        let (id, source) = extract_skill_zip(&zip_path, &stage).unwrap();
        assert_eq!(id, "project-helper");
        let root = temp.path().join("library");
        install_skill(
            &SkillSourceKind::Directory(source),
            &root.join(&id),
            &id,
            false,
        )
        .unwrap();

        let mut entries = collect_skill_entries(&mut [], &mut Vec::new());
        merge_library(
            &mut entries,
            scan_skills_dir(&root, &mut Vec::new()),
            &ExtensionLibrary::default(),
        );
        let saved = entries.iter().find(|entry| entry.skill_id == id).unwrap();
        assert!(saved.in_library);
        assert!(saved.placements.is_empty());
        assert_eq!(saved.canonical_source_target_id.as_deref(), Some(SOURCE_ID));
        assert_eq!(
            fs::read(root.join(&id).join("references/example.txt")).unwrap(),
            b"fixture payload"
        );
    }

    #[test]
    fn library_zip_rejects_paths_outside_the_archive() {
        let temp = tempfile::tempdir().unwrap();
        let zip_path = temp.path().join("unsafe.zip");
        let mut archive = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
        archive
            .start_file("../SKILL.md", zip::write::SimpleFileOptions::default())
            .unwrap();
        archive.finish().unwrap();
        assert!(extract_skill_zip(&zip_path, &temp.path().join("stage")).is_err());
        assert!(!temp.path().join("SKILL.md").exists());
    }

    fn write_skill(dir: &Path, name: &str, skill_md: &str) {
        let skill_dir = dir.join(name);
        fs::create_dir_all(&skill_dir).unwrap();
        fs::write(skill_dir.join("SKILL.md"), skill_md).unwrap();
    }

    fn instance_root(id: &str, name: &str, user_data_dir: &Path) -> CodexInstanceRoot {
        CodexInstanceRoot {
            id: id.to_string(),
            name: name.to_string(),
            user_data_dir: user_data_dir.to_string_lossy().into_owned(),
        }
    }

    #[test]
    fn parses_frontmatter_and_falls_back_to_body() {
        let (frontmatter, body) = split_frontmatter(
            "---\nname: \"My Skill\"\ndescription: Does useful things\n---\n# Title\nFirst body line\n",
        );
        let (name, description) = parse_frontmatter_fields(frontmatter.as_deref().unwrap());
        assert_eq!(name.as_deref(), Some("My Skill"));
        assert_eq!(description.as_deref(), Some("Does useful things"));
        assert_eq!(fallback_description(&body), "First body line");

        let (frontmatter, body) = split_frontmatter("# No frontmatter\n\nPlain description\n");
        assert!(frontmatter.is_none());
        assert_eq!(fallback_description(&body), "Plain description");
    }

    #[test]
    fn scan_detects_skill_and_counts_files() {
        let dir = tempfile::tempdir().unwrap();
        let skills = dir.path().join("skills");
        write_skill(
            &skills,
            "demo",
            "---\nname: demo\ndescription: Demo skill\n---\n",
        );
        fs::create_dir_all(skills.join("demo/scripts")).unwrap();
        fs::write(skills.join("demo/scripts/run.sh"), "echo hi\n").unwrap();
        fs::write(skills.join("demo/.DS_Store"), "junk").unwrap();

        let mut warnings = Vec::new();
        let scanned = scan_skills_dir(&skills, &mut warnings);
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].skill_id, "demo");
        assert_eq!(scanned[0].name, "demo");
        assert_eq!(scanned[0].description, "Demo skill");
        assert_eq!(scanned[0].file_count, 2);
        assert!(!scanned[0].content_hash.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn detects_shared_skills_directories_across_instances() {
        let home = tempfile::tempdir().unwrap();
        let default_home = home.path().join(".codex");
        let default_skills = default_home.join("skills");
        fs::create_dir_all(&default_skills).unwrap();
        let instance_dir = home.path().join("instance-a");
        fs::create_dir_all(&instance_dir).unwrap();
        std::os::unix::fs::symlink(&default_skills, instance_dir.join("skills")).unwrap();

        let roots = vec![instance_root("a", "A", &instance_dir)];
        let targets = discover_targets_with_instance_roots(home.path(), &default_home, &roots);

        let default_target = targets
            .iter()
            .find(|target| target.target_id == "codex:__default__")
            .unwrap();
        let instance_target = targets
            .iter()
            .find(|target| target.target_id == "codex:a")
            .unwrap();

        assert_eq!(
            default_target.resolved_skills_dir_path,
            instance_target.resolved_skills_dir_path
        );
        assert_eq!(
            default_target.shared_skills_group_key,
            instance_target.shared_skills_group_key
        );
        assert!(default_target
            .shared_skills_target_ids
            .contains(&"codex:a".to_string()));
        assert!(instance_target
            .shared_skills_target_ids
            .contains(&"codex:__default__".to_string()));
    }

    #[test]
    fn syncs_skill_across_directories_and_removes() {
        let home = tempfile::tempdir().unwrap();
        let default_home = home.path().join(".codex");
        let source_skills = default_home.join("skills");
        write_skill(&source_skills, "my-skill", "---\nname: my-skill\n---\n");
        fs::create_dir_all(source_skills.join("my-skill/scripts")).unwrap();
        fs::write(source_skills.join("my-skill/scripts/run.sh"), "echo hi\n").unwrap();

        let cursor_skills = home.path().join(".cursor/skills");
        fs::create_dir_all(&cursor_skills).unwrap();

        let targets = discover_targets_with_instance_roots(home.path(), &default_home, &[]);
        let request = SyncSkillRequest {
            install_only: true,
            skill_id: "my-skill".to_string(),
            source_target_id: Some("codex:__default__".to_string()),
            target_ids: vec!["cursor".to_string()],
        };
        let mut warnings = Vec::new();
        sync_skill_to_targets(&request, &targets, &mut warnings, &mut BTreeSet::new()).unwrap();
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

        let destination = cursor_skills.join("my-skill");
        assert!(destination.join("SKILL.md").is_file());
        assert!(destination.join("scripts/run.sh").is_file());

        let remove = RemoveSkillTargetsRequest {
            skill_id: "my-skill".to_string(),
            target_ids: vec!["cursor".to_string()],
        };
        assert!(
            remove_skill_from_targets(&remove, &targets, &mut BTreeSet::new())
                .unwrap()
                .is_empty()
        );
        assert!(!destination.exists());
    }

    #[test]
    fn installs_builtin_skill_from_embedded_content() {
        let home = tempfile::tempdir().unwrap();
        let default_home = home.path().join(".codex");
        fs::create_dir_all(&default_home).unwrap();
        let cursor_skills = home.path().join(".cursor/skills");
        fs::create_dir_all(&cursor_skills).unwrap();

        let targets = discover_targets_with_instance_roots(home.path(), &default_home, &[]);
        let request = SyncSkillRequest {
            install_only: true,
            skill_id: BUILTIN_SKILL_ID.to_string(),
            source_target_id: None,
            target_ids: vec!["cursor".to_string()],
        };
        let mut warnings = Vec::new();
        sync_skill_to_targets(&request, &targets, &mut warnings, &mut BTreeSet::new()).unwrap();

        let installed =
            fs::read_to_string(cursor_skills.join(BUILTIN_SKILL_ID).join("SKILL.md")).unwrap();
        assert!(installed.contains("cockpit-local"));

        let detail = skill_detail_for_targets(BUILTIN_SKILL_ID, None, &targets).unwrap();
        assert_eq!(detail.files, vec!["SKILL.md".to_string()]);
        assert!(detail.skill_md_content.contains("cockpit-local"));
    }

    #[test]
    fn rejects_path_traversal_skill_ids() {
        assert!(validate_skill_id("../foo").is_err());
        assert!(validate_skill_id("a/b").is_err());
        assert!(validate_skill_id("a\\b").is_err());
        assert!(validate_skill_id("..").is_err());
        assert!(validate_skill_id(".").is_err());
        assert!(validate_skill_id("").is_err());
        assert!(validate_skill_id("ok-name").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn skips_writing_back_to_the_source_directory() {
        let home = tempfile::tempdir().unwrap();
        let default_home = home.path().join(".codex");
        let skills = default_home.join("skills");
        write_skill(&skills, "shared-skill", "---\nname: shared-skill\n---\n");

        let targets = discover_targets_with_instance_roots(home.path(), &default_home, &[]);
        let request = SyncSkillRequest {
            install_only: true,
            skill_id: "shared-skill".to_string(),
            source_target_id: Some("codex:__default__".to_string()),
            target_ids: vec!["codex:__default__".to_string()],
        };
        let mut warnings = Vec::new();
        sync_skill_to_targets(&request, &targets, &mut warnings, &mut BTreeSet::new()).unwrap();
        assert!(warnings
            .iter()
            .any(|warning| warning.contains("已是源技能目录")));
        assert!(skills.join("shared-skill/SKILL.md").is_file());
    }

    #[test]
    fn active_skill_source_paths_and_codex_disable_precedence_are_preserved() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let codex = home.join(".codex");
        fs::create_dir(&codex).unwrap();
        write_skill(
            &home.join(".agents/skills"),
            "docs",
            "---\nname: docs\n---\nbody",
        );
        let md = home.join(".agents/skills/docs/SKILL.md");
        fs::write(codex.join("config.toml"),format!("[[skills.config]]\nname='docs'\nenabled=true\n[[skills.config]]\npath={}\nenabled=false\n",toml_edit::Value::from(md.to_string_lossy().as_ref()))).unwrap();
        let mut targets = discover_targets_with_instance_roots(home, &codex, &[]);
        targets.retain(|t| matches!(t.platform_key.as_str(), "codex" | "agents"));
        let mut warnings = vec![];
        let mut entries = collect_skill_entries(&mut targets, &mut warnings);
        apply_visibility(&mut entries, &targets, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        let docs = entries.iter().find(|e| e.skill_id == "docs").unwrap();
        assert_eq!(docs.placements.len(), 2);
        let site = docs
            .placements
            .iter()
            .find(|p| p.target_id.starts_with("codex"))
            .unwrap();
        assert_eq!(site.inherited_from.as_deref(), Some("agents"));
        assert!(site.disabled);
        assert!(
            !docs
                .placements
                .iter()
                .find(|p| p.target_id == "agents")
                .unwrap()
                .disabled
        );
    }

    #[test]
    fn install_only_preserves_variants_while_explicit_sync_replaces_the_selected_skill() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let codex = home.join(".codex");
        write_skill(&codex.join("skills"), "docs", "original");
        write_skill(&home.join(".cursor/skills"), "docs", "local");
        let targets = discover_targets_with_instance_roots(home, &codex, &[]);
        let mut req = SyncSkillRequest {
            install_only: true,
            skill_id: "docs".into(),
            source_target_id: Some("codex:__default__".into()),
            target_ids: vec!["cursor".into(), "unknown".into()],
        };
        let mut changed = BTreeSet::new();
        let errors = sync_skill_to_targets(&req, &targets, &mut vec![], &mut changed).unwrap();
        assert!(changed.is_empty());
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].target_id, "unknown");
        let target = home.join(".cursor/skills/docs/SKILL.md");
        assert_eq!(fs::read_to_string(&target).unwrap(), "local");
        req.install_only = false;
        sync_skill_to_targets(&req, &targets, &mut vec![], &mut changed).unwrap();
        assert_eq!(changed, BTreeSet::from(["cursor".to_owned()]));
        assert_eq!(fs::read_to_string(&target).unwrap(), "original");
        fs::remove_file(&target).unwrap();
        fs::write(target.with_file_name("important"), "keep").unwrap();
        assert_eq!(
            sync_skill_to_targets(&req, &targets, &mut vec![], &mut BTreeSet::new())
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            fs::read_to_string(target.with_file_name("important")).unwrap(),
            "keep"
        );
    }

    #[test]
    fn online_extracts_only_the_selected_skill_from_the_archive() {
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("repo.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for file in [
            "a/SKILL.md",
            "a/resources/info.txt",
            "b/SKILL.md",
            "ab/SKILL.md",
        ] {
            zip.start_file(
                format!("project-HEAD/skills/{file}"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(file.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let stage = tmp.path().join("stage");
        let (id, root) = extract_selected_zip(&path, &stage, Some(("skills/a", "a"))).unwrap();
        assert_eq!(id, "a");
        assert!(!stage.join("b").exists());
        assert_eq!(
            fs::read_to_string(root.join("resources/info.txt")).unwrap(),
            "a/resources/info.txt"
        );
    }

    #[cfg(unix)]
    #[test]
    fn removing_link_only_unlinks_the_placement_and_keeps_the_source() {
        let dir = tempfile::tempdir().unwrap();
        write_skill(dir.path(), "original", "# User data");
        let origin = dir.path().join("original");
        let link = dir.path().join("installed");
        std::os::unix::fs::symlink(&origin, &link).unwrap();
        remove_skill_dir(&link).unwrap();
        assert!(!link.exists());
        assert!(origin.join("SKILL.md").exists());
    }
}
