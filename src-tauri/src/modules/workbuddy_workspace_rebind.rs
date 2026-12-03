//! Relocate WorkBuddy's workspace-keyed history before updating the local session index.
use rusqlite::{params, Connection, OpenFlags, TransactionBehavior};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

// An SQLite error can release its writer lock before file cleanup finishes.
static REBIND_LOCK: Mutex<()> = Mutex::new(());

pub(super) fn session_columns(db: &Connection) -> rusqlite::Result<HashSet<String>> {
    let mut query = db.prepare("SELECT name FROM pragma_table_info('sessions')")?;
    let columns = query.query_map([], |row| row.get(0))?;
    columns.collect()
}

fn workspace_base(path: &str) -> String {
    path.split(['/', '\\', ':', '-'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn prefix_at_byte_limit(value: &str, mut limit: usize) -> &str {
    limit = limit.min(value.len());
    while !value.is_char_boundary(limit) {
        limit -= 1;
    }
    &value[..limit]
}

fn project_key(base: &str) -> String {
    if base.len() <= 255 {
        return base.to_owned();
    }
    let mut hash = base.bytes().fold(5381u32, |hash, byte| {
        hash.wrapping_mul(33) ^ u32::from(byte)
    });
    let mut digits = Vec::new();
    loop {
        digits.push(char::from(
            b"0123456789abcdefghijklmnopqrstuvwxyz"[(hash % 36) as usize],
        ));
        hash /= 36;
        if hash == 0 {
            break;
        }
    }
    format!(
        "{}-{}",
        prefix_at_byte_limit(base, 180),
        digits.into_iter().rev().collect::<String>()
    )
}

fn workspace_path(path: &Path) -> Result<String, String> {
    let value = path
        .to_str()
        .ok_or_else(|| format!("Workspace path is not valid Unicode: {}", path.display()))?;
    #[cfg(windows)]
    let value = if let Some(tail) = value.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{tail}")
    } else {
        value.strip_prefix(r"\\?\").unwrap_or(value).to_owned()
    };
    Ok(value.replace('\\', "/"))
}

fn canonical_old_workspace(path: &Path) -> Option<PathBuf> {
    for ancestor in path.ancestors() {
        match ancestor.canonicalize() {
            Ok(canonical) => {
                // A rename removes the leaf, but existing parent aliases still
                // tell us the real path used by WorkBuddy when writing the history.
                let suffix = path.strip_prefix(ancestor).ok()?;
                return Some(canonical.join(suffix));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => break,
        }
    }
    None
}

fn component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && value.trim() == value
        && !value.contains(['/', '\\', '\0'])
        && !matches!(value, "." | "..")
        && Path::new(value)
            .file_name()
            .is_some_and(|name| name == value)
}

fn no_follow(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match path.symlink_metadata() {
        Ok(metadata) if metadata.is_symlink() => Err(io::Error::other(format!(
            "Unexpected symlink in WorkBuddy history: {}",
            path.display()
        ))),
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn io_error(action: &str, path: &Path, error: io::Error) -> String {
    format!("{action} ({}): {error}", path.display())
}

fn ensure_directory(path: &Path) -> io::Result<bool> {
    match fs::create_dir(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if no_follow(path)?.is_some_and(|metadata| metadata.is_dir()) {
                Ok(false)
            } else {
                Err(error)
            }
        }
        Err(error) => Err(error),
    }
}

fn alias(project: &Path, id: &str) -> io::Result<Option<String>> {
    let binding = project.join(format!("{id}.acp-session.json"));
    let Some(metadata) = no_follow(&binding)? else {
        return Ok(None);
    };
    if !metadata.is_file() {
        return Err(io::Error::other("ACP binding is not a file"));
    }
    let data: serde_json::Value = serde_json::from_reader(File::open(&binding)?)?;
    let target = data.get("acpSessionId").and_then(serde_json::Value::as_str);
    match target {
        Some(target) if component(target) => Ok(Some(target.to_owned())),
        _ => Err(io::Error::other(format!(
            "Invalid ACP binding: {}",
            binding.display()
        ))),
    }
}

fn has_transcript(project: &Path, id: &str) -> io::Result<bool> {
    let Some(directory) = no_follow(project)? else {
        return Ok(false);
    };
    if !directory.is_dir() {
        return Err(io::Error::other(format!(
            "Invalid history directory: {}",
            project.display()
        )));
    }
    if no_follow(&project.join(format!("{id}.jsonl")))?.is_some_and(|file| file.is_file()) {
        return Ok(true);
    }
    if let Some(target) = alias(project, id)? {
        return Ok(
            no_follow(&project.join(format!("{target}.jsonl")))?.is_some_and(|file| file.is_file())
        );
    }
    Ok(false)
}

fn source_project(
    projects: &Path,
    bases: &[String],
    id: &str,
    has_activity: bool,
) -> Result<Option<PathBuf>, String> {
    let find = || -> io::Result<Option<PathBuf>> {
        let keys = bases
            .iter()
            .map(|base| project_key(base))
            .collect::<Vec<_>>();
        let mut sidecar_project = None;
        for key in &keys {
            let directory = projects.join(key);
            if has_transcript(&directory, id)? {
                return Ok(Some(directory));
            }
            if !has_activity && sidecar_project.is_none() {
                for member in session_members(id) {
                    if no_follow(&directory.join(member))?.is_some() {
                        sidecar_project = Some(directory);
                        break;
                    }
                }
            }
        }

        let long = bases
            .iter()
            .filter(|base| base.len() > 255)
            .collect::<Vec<_>>();
        if long.is_empty() {
            return Ok(sidecar_project);
        }
        let mut candidates = Vec::new();
        let entries = match fs::read_dir(projects) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(sidecar_project),
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let Some(key) = name.to_str() else { continue };
            if keys.iter().any(|known| known == key) || !entry.file_type()?.is_dir() {
                continue;
            }
            let Some(base) = long
                .iter()
                .find(|base| key.starts_with(prefix_at_byte_limit(base, 180)))
            else {
                continue;
            };
            if has_transcript(&entry.path(), id)? {
                let unhashed = key
                    .rsplit_once('-')
                    .filter(|(_, suffix)| {
                        !suffix.is_empty()
                            && suffix.len() <= 8
                            && suffix
                                .bytes()
                                .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase())
                    })
                    .map_or(key, |(prefix, _)| prefix);
                let compatible = unhashed.len() > prefix_at_byte_limit(base, 180).len()
                    && base.starts_with(unhashed);
                candidates.push((entry.path(), compatible));
            }
        }
        match candidates.as_slice() {
            [(path, true)] => Ok(Some(path.clone())),
            [] => Ok(sidecar_project),
            _ => Err(io::Error::other(
                "Cannot uniquely identify the older WorkBuddy history directory",
            )),
        }
    };
    find().map_err(|error| {
        io_error(
            &format!("Cannot locate WorkBuddy history for {id}"),
            projects,
            error,
        )
    })
}

fn files_match(source: &Path, destination: &Path, size: u64) -> io::Result<bool> {
    let mut left = BufReader::new(File::open(source)?);
    let mut right = BufReader::new(File::open(destination)?);
    let mut first = [0u8; 8192];
    let mut second = [0u8; 8192];
    let mut remaining = size;
    while remaining > 0 {
        let length = remaining.min(first.len() as u64) as usize;
        left.read_exact(&mut first[..length])?;
        right.read_exact(&mut second[..length])?;
        if first[..length] != second[..length] {
            return Ok(false);
        }
        remaining -= length as u64;
    }
    Ok(left.read(&mut first[..1])? == 0 && right.read(&mut second[..1])? == 0)
}

#[derive(Default)]
struct CopiedHistory {
    created: Vec<(PathBuf, bool)>,
}

impl CopiedHistory {
    fn directory(&mut self, path: &Path) -> io::Result<()> {
        if ensure_directory(path)? {
            self.created.push((path.to_owned(), true));
        }
        Ok(())
    }

    fn copy(&mut self, source: &Path, destination: &Path) -> io::Result<()> {
        if source == destination {
            return Ok(());
        }
        let Some(metadata) = no_follow(source)? else {
            return if no_follow(destination)?.is_some() {
                Err(history_conflict(destination))
            } else {
                Ok(())
            };
        };
        if metadata.is_dir() {
            if let Some(existing) = no_follow(destination)? {
                if !existing.is_dir() {
                    return Err(history_conflict(destination));
                }
                for child in fs::read_dir(destination)? {
                    let child = child?;
                    if no_follow(&source.join(child.file_name()))?.is_none() {
                        return Err(history_conflict(&child.path()));
                    }
                }
            } else {
                self.directory(destination)?;
            }
            for children in fs::read_dir(source)? {
                let child = children?;
                self.copy(&child.path(), &destination.join(child.file_name()))?;
            }
            return Ok(());
        }
        if !metadata.is_file() {
            return Err(io::Error::other(format!(
                "Invalid history file: {}",
                source.display()
            )));
        }
        if let Some(existing) = no_follow(destination)? {
            if existing.is_file()
                && existing.len() == metadata.len()
                && files_match(source, destination, metadata.len())?
            {
                return Ok(());
            }
            return Err(history_conflict(destination));
        }

        let parent = destination
            .parent()
            .ok_or_else(|| io::Error::other("Missing destination parent"))?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        io::copy(&mut File::open(source)?, temporary.as_file_mut())?;
        temporary.as_file().sync_all()?;
        temporary
            .persist_noclobber(destination)
            .map_err(|error| error.error)?;
        self.created.push((destination.to_owned(), false));
        Ok(())
    }

    fn rollback(mut self, cause: String) -> String {
        let mut errors = vec![cause];
        for (path, is_directory) in self.created.drain(..).rev() {
            let result = if is_directory {
                fs::remove_dir(&path)
            } else {
                fs::remove_file(&path)
            };
            if let Err(error) = result {
                errors.push(io_error(
                    "Could not roll back WorkBuddy history",
                    &path,
                    error,
                ));
            }
        }
        errors.join("\n")
    }
}

fn history_conflict(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("Different history already exists at {}", path.display()),
    )
}

fn session_members(id: &str) -> [String; 6] {
    [
        id.to_owned(),
        format!("{id}.jsonl"),
        format!("{id}.acp-session.json"),
        format!("{id}.meta.json"),
        format!("{id}.file-rollback.ndjson"),
        format!("{id}.quickask"),
    ]
}

/// Only the index of the selected instance is updated, after its files are ready.
pub(super) fn rebind_workspace(
    root: &Path,
    old_cwd: &str,
    target: &Path,
    ensure_idle: impl Fn() -> Result<(), String>,
) -> Result<usize, String> {
    if !Path::new(old_cwd).is_absolute() || !target.is_absolute() {
        return Err("Select an absolute WorkBuddy workspace path.".to_owned());
    }
    let target = target
        .canonicalize()
        .map_err(|error| io_error("Cannot open the new workspace", target, error))?;
    if !target.is_dir() {
        return Err("The new WorkBuddy workspace must be a directory.".to_owned());
    }
    let new_cwd = workspace_path(&target)?;
    if old_cwd == new_cwd {
        return Err("Select a different WorkBuddy workspace directory.".to_owned());
    }
    let _guard = REBIND_LOCK
        .lock()
        .map_err(|_| "Cannot lock WorkBuddy workspace rebinding.")?;
    let db_path = root.join("workbuddy.db");
    let projects = root.join("projects");
    if !no_follow(&db_path)
        .map_err(|error| io_error("Cannot access the WorkBuddy index", &db_path, error))?
        .is_some_and(|metadata| metadata.is_file())
    {
        return Err("The WorkBuddy instance has no session database.".to_owned());
    }
    if no_follow(&projects)
        .map_err(|error| io_error("Cannot access WorkBuddy history", &projects, error))?
        .is_some_and(|metadata| !metadata.is_dir())
    {
        return Err("The WorkBuddy history directory is invalid.".to_owned());
    }

    ensure_idle()?;
    let mut db = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|error| format!("Cannot open the WorkBuddy index: {error}"))?;
    let transaction = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| format!("Cannot lock the WorkBuddy index: {error}"))?;
    let columns = session_columns(&transaction)
        .map_err(|error| format!("Cannot read the WorkBuddy index schema: {error}"))?;
    let local = if columns.contains("transport") {
        " AND transport = 'local'"
    } else {
        ""
    };
    let has_activity = if columns.contains("last_activity_at") {
        "last_activity_at IS NOT NULL"
    } else {
        // The older schema cannot prove that a row never had history.
        "1"
    };
    let workspace_filter = format!("cwd = ?1 AND deleted_at IS NULL{local}");
    let ids = (|| -> rusqlite::Result<Vec<(String, bool)>> {
        let mut query = transaction.prepare(&format!(
            "SELECT id, {has_activity} FROM sessions WHERE {workspace_filter} ORDER BY id"
        ))?;
        let rows = query.query_map([old_cwd], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    })()
    .map_err(|error| format!("Cannot read WorkBuddy sessions: {error}"))?;
    if ids.is_empty() {
        return Ok(0);
    }

    let mut bases = Vec::new();
    if let Some(canonical) = canonical_old_workspace(Path::new(old_cwd)) {
        bases.push(workspace_base(&workspace_path(&canonical)?));
    }
    let raw_base = workspace_base(old_cwd);
    if !bases.contains(&raw_base) {
        bases.push(raw_base);
    }
    let destination_key = project_key(&workspace_base(&new_cwd));
    if !component(&destination_key) || bases.iter().any(|base| !component(&project_key(base))) {
        return Err("WorkBuddy cannot address history for this workspace path.".to_owned());
    }
    let destination = projects.join(destination_key);
    let mut copied = CopiedHistory::default();
    let result = (|| {
        for (id, has_activity) in &ids {
            if !component(id) {
                return Err(format!("Invalid WorkBuddy session ID: {id}"));
            }
            let Some(source) = source_project(&projects, &bases, id, *has_activity)? else {
                if *has_activity {
                    return Err(format!("Missing WorkBuddy history for session {id}."));
                }
                // An empty session still must not acquire a different transcript at the target.
                for member in session_members(id) {
                    let target = destination.join(member);
                    if no_follow(&target)
                        .map_err(|error| io_error("Cannot check the new history", &target, error))?
                        .is_some()
                    {
                        return Err(history_conflict(&target).to_string());
                    }
                }
                continue;
            };
            if source == destination {
                continue;
            }
            let alias_id = alias(&source, id)
                .map_err(|error| io_error("Cannot read ACP binding", &source, error))?;
            copied.directory(&destination).map_err(|error| {
                io_error(
                    "Cannot create the new history directory",
                    &destination,
                    error,
                )
            })?;
            let members = session_members(id)
                .into_iter()
                .chain(alias_id.map(|id| format!("{id}.jsonl")));
            for member in members {
                let target = destination.join(&member);
                copied
                    .copy(&source.join(member), &target)
                    .map_err(|error| io_error("Cannot copy WorkBuddy history", &target, error))?;
            }
        }
        ensure_idle()?;
        let updated = transaction
            .execute(
                &format!("UPDATE sessions SET cwd = ?2 WHERE {workspace_filter}"),
                params![old_cwd, new_cwd],
            )
            .map_err(|error| format!("Cannot update the WorkBuddy index: {error}"))?;
        if updated != ids.len() {
            return Err("WorkBuddy session index changed during rebinding.".to_owned());
        }
        transaction
            .execute_batch("COMMIT")
            .map_err(|error| format!("Cannot commit the WorkBuddy index: {error}"))?;
        Ok(updated)
    })();
    result.map_err(|error| copied.rollback(error))
}
