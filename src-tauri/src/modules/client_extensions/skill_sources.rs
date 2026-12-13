//! Only index standard plugin skill roots. Cache entries are not evidence
//! that a plugin is enabled, and must never become install or removal targets.
use crate::modules::client_extensions::{self, client, ExtensionClientTarget};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

pub(super) fn discover_targets() -> (Vec<ExtensionClientTarget>, Vec<String>) {
    let (mut targets, mut warnings) = client_extensions::discover_targets();
    let caches = targets
        .iter()
        .filter(|t| t.detected && matches!(t.platform_key.as_str(), "codex" | "claude_code"))
        .filter_map(|t| {
            Some((
                t.display_name.clone(),
                Path::new(t.skills_dir_path.as_ref()?)
                    .parent()?
                    .join("plugins/cache"),
            ))
        });
    let sources = plugin_sources(caches, &mut warnings);
    targets.extend(sources);
    client_extensions::apply_skills_sharing(&mut targets);
    (targets, warnings)
}

fn plugin_sources(
    roots: impl Iterator<Item = (String, PathBuf)>,
    warnings: &mut Vec<String>,
) -> Vec<ExtensionClientTarget> {
    let mut visited = HashSet::new();
    let mut sources = vec![];
    for (name, root) in roots {
        if !root.is_dir() {
            continue;
        }
        let mut layer = vec![root.clone()];
        // <marketplace>/<package>/<version>/skills, not an arbitrary recursive search.
        for _ in 0..3 {
            let mut children = Vec::new();
            for dir in layer {
                let real = match dir.canonicalize() {
                    Ok(r) => r,
                    Err(e) => {
                        warnings.push(format!("{}: {e}", dir.display()));
                        continue;
                    }
                };
                if !visited.insert(real) {
                    continue;
                }
                let items = match fs::read_dir(&dir) {
                    Ok(items) => items,
                    Err(e) => {
                        warnings.push(format!("{}: {e}", dir.display()));
                        continue;
                    }
                };
                for item in items {
                    let entry = match item {
                        Ok(item) => item,
                        Err(e) => {
                            warnings.push(e.to_string());
                            continue;
                        }
                    };
                    if entry.file_type().is_ok_and(|ty| ty.is_dir())
                        && !entry.file_name().to_string_lossy().starts_with('.')
                    {
                        children.push(entry.path());
                    }
                }
            }
            layer = children;
        }
        layer.sort();
        for path in layer {
            let dir = path.join("skills");
            if !dir.is_dir() {
                continue;
            }
            let Ok(real) = dir.canonicalize() else {
                continue;
            };
            if !visited.insert(real.clone()) {
                continue;
            }
            let package = path.strip_prefix(&root).unwrap_or(&path);
            let label = format!("{} · {}", name, package.display());
            let mut t = client("plugin_cache", &label, &dir, None, Some(dir.clone()));
            t.target_id = format!("plugin:{}", real.display());
            t.is_default_instance = false;
            t.skills_read_only = true;
            sources.push(t);
        }
    }
    sources
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plugin_sources_are_deduplicated_and_not_write_targets() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir_all(root.join("store/utility/1.0.0/skills/demo")).unwrap();
        fs::write(
            root.join("store/utility/1.0.0/skills/demo/SKILL.md"),
            "body",
        )
        .unwrap();
        fs::create_dir_all(root.join("store/utility/1.0.0/nested/skills")).unwrap();
        let mut targets = plugin_sources(
            [("Codex".into(), root.into()), ("Alt".into(), root.into())].into_iter(),
            &mut vec![],
        );
        assert_eq!(targets.len(), 1);
        assert!(targets[0].skills_read_only);
        client_extensions::apply_skills_sharing(&mut targets);
        assert!(super::super::skill_destination(&targets[0], "demo").is_none());
        assert!(
            super::super::collect_skill_entries(&mut targets, &mut vec![])
                .iter()
                .any(|e| e.skill_id == "demo")
        );
    }
}
