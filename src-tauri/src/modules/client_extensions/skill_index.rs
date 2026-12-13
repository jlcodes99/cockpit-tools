//! A session-local index. Check stamps for every directory (add/remove), file
//! (edits) and root symlink (retarget). Never cache file contents or a failed scan.
use super::{
    fallback_description, find_skill_md, parse_frontmatter_fields, split_frontmatter,
    truncate_chars, ScannedSkill,
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    time::SystemTime,
};

const MAX_INDEX_PATHS: usize = 32_768;
const SUMMARY_BYTES: u64 = 64 * 1024;
const MAX_DOCUMENT_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    modified: SystemTime,
    length: u64,
    dir: bool,
}
fn stamp(path: &Path) -> io::Result<Stamp> {
    let m = fs::metadata(path)?;
    Ok(Stamp {
        modified: m.modified()?,
        length: m.len(),
        dir: m.is_dir(),
    })
}

struct Indexed {
    files: Vec<(PathBuf, Stamp)>,
    count: usize,
    hash: String,
    name: Option<String>,
    description: String,
}
impl Indexed {
    fn valid(&self) -> bool {
        self.files
            .iter()
            .all(|(path, old)| stamp(path).as_ref().is_ok_and(|now| now == old))
    }
}

#[derive(Default)]
struct Index {
    entries: HashMap<PathBuf, Arc<Indexed>>,
    paths: usize,
}
static INDEX: LazyLock<Mutex<Index>> = LazyLock::new(Default::default);
fn remember(root: PathBuf, entry: Arc<Indexed>) {
    if entry.files.len() > MAX_INDEX_PATHS {
        return;
    }
    let mut index = INDEX.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = index.entries.remove(&root) {
        index.paths -= old.files.len();
    }
    if index.paths + entry.files.len() > MAX_INDEX_PATHS {
        *index = Index::default();
    }
    index.paths += entry.files.len();
    index.entries.insert(root, entry);
}

pub(super) fn read_document(path: &Path) -> Result<String, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_DOCUMENT_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
        return Err(format!("{}: SKILL.md > 4 MiB", path.display()));
    }
    String::from_utf8(bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn walk(root: &Path) -> io::Result<Vec<(PathBuf, Stamp)>> {
    let mut items = vec![];
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        let m = stamp(&dir)?;
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if entry.file_name() == ".DS_Store" {
                continue;
            }
            let ty = entry.file_type()?;
            if ty.is_dir() {
                dirs.push(entry.path());
            } else if ty.is_file() {
                items.push((entry.path(), stamp(&entry.path())?));
            }
            if dirs.len() + items.len() > MAX_INDEX_PATHS {
                return Err(io::Error::other("SKILL.md: too many files"));
            }
        }
        items.push((dir, m));
    }
    items.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Ok(items)
}

pub(super) fn list(root: &Path) -> Result<Vec<String>, String> {
    let entries = walk(root).map_err(|e| format!("{}: {e}", root.display()))?;
    Ok(entries
        .into_iter()
        .filter(|(_, s)| !s.dir)
        .filter_map(|(file, _)| {
            file.strip_prefix(root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
        })
        .collect())
}

fn load(root: &Path, md: &Path) -> io::Result<Arc<Indexed>> {
    let existing = INDEX
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entries
        .get(root)
        .cloned();
    if let Some(old) = existing.filter(|x| x.valid()) {
        return Ok(old);
    }
    let files = walk(root)?;
    let mut count = 0;
    let mut h = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut chunks = 0;
    for (file, s) in files.iter().filter(|(_, s)| !s.dir) {
        let relative = file
            .strip_prefix(root)
            .map_err(io::Error::other)?
            .to_string_lossy()
            .replace('\\', "/");
        count += 1;
        h.update(relative.as_bytes());
        h.update([0]);
        h.update(s.length.to_le_bytes());
        let mut stream = fs::File::open(file)?;
        loop {
            let n = stream.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            h.update(&buffer[..n]);
            chunks += 1;
            if chunks % 128 == 0 {
                std::thread::yield_now();
            }
        }
    }
    let mut bytes = vec![];
    fs::File::open(md)?
        .take(SUMMARY_BYTES)
        .read_to_end(&mut bytes)?;
    let content = String::from_utf8_lossy(&bytes);
    let (meta, body) = split_frontmatter(&content);
    let (name, desc) = meta
        .as_deref()
        .map(parse_frontmatter_fields)
        .unwrap_or_default();
    let value = Arc::new(Indexed {
        files,
        count,
        hash: format!("{:x}", h.finalize()),
        name: name.filter(|n| !n.trim().is_empty()),
        description: truncate_chars(
            &desc
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| fallback_description(&body)),
            512,
        ),
    });
    if !value.valid() {
        return Err(io::Error::other("skill changed during scan"));
    }
    remember(root.to_path_buf(), value.clone());
    Ok(value)
}

pub(super) fn scan_one(path: &Path) -> Result<Option<ScannedSkill>, String> {
    let Some(md) = find_skill_md(path) else {
        return Ok(None);
    };
    let root = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let item = load(&root, &md).map_err(|e| format!("{}: {e}", path.display()))?;
    let id = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("SKILL.md")?
        .to_owned();
    Ok(Some(ScannedSkill {
        name: item.name.clone().unwrap_or_else(|| id.clone()),
        description: item.description.clone(),
        skill_id: id,
        path: path.to_owned(),
        file_count: item.count,
        content_hash: item.hash.clone(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_directory_detects_nested_changes_and_deletion() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let doc = root.join("SKILL.md");
        fs::write(&doc, "first").unwrap();
        fs::create_dir(root.join("scripts")).unwrap();
        let first = load(root, &doc).unwrap();
        assert!(Arc::ptr_eq(&first, &load(root, &doc).unwrap()));
        let child = root.join("scripts/task.py");
        fs::write(&child, "old").unwrap();
        let added = load(root, &doc).unwrap();
        assert_eq!(added.count, 2);
        assert_ne!(first.hash, added.hash);
        fs::write(&child, "updated").unwrap();
        assert_ne!(added.hash, load(root, &doc).unwrap().hash);
        fs::remove_file(&child).unwrap();
        assert_eq!(first.hash, load(root, &doc).unwrap().hash);
        fs::remove_file(&doc).unwrap();
        assert!(scan_one(root).unwrap().is_none());
    }
}
