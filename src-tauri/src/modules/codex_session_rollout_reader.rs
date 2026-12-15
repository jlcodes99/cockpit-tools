//! Bounded metadata reads for plain and compressed durable rollout files.
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

pub(super) const METADATA_LIMIT: u64 = 1024 * 1024;
pub(super) const COMPRESSED_TOKEN_RECORD_LIMIT: usize = 1024 * 1024;

pub(super) fn token_totals(info: &serde_json::Value) -> Option<(u64, u64, u64)> {
    let usage = info.get("total_token_usage")?;
    let count = |key: &str| {
        usage
            .get(key)
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0)
    };
    Some((
        count("input_tokens"),
        count("output_tokens"),
        count("total_tokens"),
    ))
}

// Detect the frame itself: restore/import staging files deliberately use .tmp.
pub(in crate::modules) fn open(path: &Path) -> io::Result<Box<dyn Read>> {
    let mut input = BufReader::new(File::open(path)?);
    let magic = input.fill_buf()?;
    let compressed = magic.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]);
    if compressed || path.extension().is_some_and(|extension| extension == "zst") {
        let mut decoder = zstd::stream::read::Decoder::with_buffer(input)?;
        decoder.window_log_max(27)?;
        Ok(Box::new(decoder))
    } else {
        Ok(Box::new(input))
    }
}

pub(super) fn metadata(path: &Path) -> io::Result<Option<serde_json::Value>> {
    metadata_with_bytes(path).map(|(value, _)| value)
}

pub(super) fn metadata_with_bytes(path: &Path) -> io::Result<(Option<serde_json::Value>, u64)> {
    let mut reader = BufReader::new(open(path)?.take(METADATA_LIMIT + 1));
    let mut consumed = 0usize;
    let mut line = Vec::new();
    loop {
        line.clear();
        let count = reader.read_until(b'\n', &mut line)?;
        if count == 0 {
            return Ok((None, consumed as u64));
        }
        consumed += count;
        if consumed as u64 > METADATA_LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "rollout metadata exceeds 1 MiB",
            ));
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&line) else {
            return Ok((None, consumed as u64));
        };
        return Ok((
            (value.get("type").and_then(serde_json::Value::as_str) == Some("session_meta"))
                .then_some(value),
            consumed as u64,
        ));
    }
}

pub(in crate::modules) fn is_compressed(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "zst")
}

// The official state DB points at the current physical rollout after revert.
// Only use paths to choose among files already discovered under this profile.
pub(super) fn current_heads(root: &Path) -> Result<HashMap<String, PathBuf>, String> {
    let database = [
        root.join("state_5.sqlite"),
        root.join("sqlite/state_5.sqlite"),
    ]
    .into_iter()
    .find(|path| path.is_file());
    let Some(database) = database else {
        return Ok(HashMap::new());
    };
    let connection = rusqlite::Connection::open_with_flags(
        &database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(|error| error.to_string())?;
    connection
        .busy_timeout(std::time::Duration::from_millis(100))
        .map_err(|error| error.to_string())?;
    let mut statement = connection
        .prepare("SELECT id, rollout_path FROM threads WHERE rollout_path IS NOT NULL LIMIT 250001")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?;
    let mut heads = HashMap::new();
    for row in rows {
        let (id, path) = row.map_err(|error| error.to_string())?;
        if heads.len() >= 250000 {
            return Err("rollout head catalogue exceeds bounded scan".into());
        }
        let path = PathBuf::from(path);
        heads.insert(
            id,
            if path.is_absolute() {
                path
            } else {
                root.join(path)
            },
        );
    }
    Ok(heads)
}

pub(super) fn same_storage_path(left: &Path, right: &Path) -> bool {
    let plain = |path: &Path| {
        if is_compressed(path) {
            path.with_extension("")
        } else {
            path.to_path_buf()
        }
    };
    let (left, right) = (plain(left), plain(right));
    #[cfg(windows)]
    {
        left == right || same_windows_rollout_path(&left, &right)
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

// Profile copy can store a canonical (verbatim) path in SQLite while discovery
// starts from an ordinary path. Compare spellings only, never resolve links or
// fold the case of filenames: two physical segments may share one thread ID.
#[cfg(windows)]
fn same_windows_rollout_path(left: &Path, right: &Path) -> bool {
    use std::path::{Component, Prefix};

    if !left.is_absolute() || !right.is_absolute() {
        return false;
    }
    let (mut a, mut b) = (left.components(), right.components());
    let (Some(Component::Prefix(p)), Some(Component::Prefix(q))) = (a.next(), b.next()) else {
        return false;
    };
    let same_root = match (p.kind(), q.kind()) {
        (Prefix::Disk(x), Prefix::VerbatimDisk(y)) | (Prefix::VerbatimDisk(x), Prefix::Disk(y)) => {
            x.eq_ignore_ascii_case(&y)
        }
        (Prefix::UNC(s, h), Prefix::VerbatimUNC(t, k))
        | (Prefix::VerbatimUNC(s, h), Prefix::UNC(t, k)) => s == t && h == k,
        _ => false,
    };
    // A trailing dot/space can name a different entry in the verbatim namespace.
    same_root
        && a.clone().all(|component| match component {
            Component::RootDir => true,
            Component::Normal(name) => !matches!(name.as_encoded_bytes().last(), Some(b'.' | b' ')),
            _ => false,
        })
        && a.eq(b)
}

pub(crate) fn materialize_bounded(source: &Path, target: &Path) -> io::Result<()> {
    use std::io::Write;
    let before = std::fs::metadata(source)?;
    let mut input = open(source)?;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    let started = std::time::Instant::now();
    let mut bytes = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        bytes += count as u64;
        if bytes > 512 * 1024 * 1024 || started.elapsed() > std::time::Duration::from_secs(15) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "rollout materialization exceeds bounded scan",
            ));
        }
        output.write_all(&buffer[..count])?;
        std::thread::yield_now();
    }
    let after = std::fs::metadata(source)?;
    if before.len() != after.len() || before.modified()? != after.modified()? {
        return Err(io::Error::other("rollout changed while preparing export"));
    }
    output.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_aliases_respect_directory_and_platform() {
        let windows = cfg!(windows);
        for (left, right, expected) in [
            ("sessions/a.jsonl", "sessions/a.jsonl.zst", true),
            ("sessions/a.jsonl", "archived_sessions/a.jsonl.zst", false),
            (r"c:/项目/a.jsonl", r"\\?\C:\项目\a.jsonl.zst", windows),
            (
                r"\\host\share\a.jsonl",
                r"\\?\UNC\host\share\a.jsonl",
                windows,
            ),
        ] {
            let (a, b) = (Path::new(left), Path::new(right));
            assert_eq!(same_storage_path(a, b), expected, "{left} vs {right}");
            assert_eq!(same_storage_path(b, a), expected, "{right} vs {left}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn sqlite_verbatim_head_matches_compressed_rollout() {
        let temp = tempfile::tempdir().unwrap();
        let compressed = temp.path().join("rollout-current.jsonl.zst");
        File::create(&compressed).unwrap();
        // The database can reference the canonical plain path after compression.
        let stored = compressed.canonicalize().unwrap().with_extension("");
        let db = rusqlite::Connection::open(temp.path().join("state_5.sqlite")).unwrap();
        db.execute("CREATE TABLE threads (id TEXT, rollout_path TEXT)", [])
            .unwrap();
        db.execute(
            "INSERT INTO threads VALUES ('shared', ?1)",
            [stored.to_str().unwrap()],
        )
        .unwrap();
        drop(db);

        let heads = current_heads(temp.path()).unwrap();
        assert!(same_storage_path(&heads["shared"], &compressed));
    }

    #[test]
    fn distinct_storage_paths_stay_distinct() {
        let head = Path::new(r"\\?\C:\data\sessions\a.jsonl");
        for other in [
            r"D:\data\sessions\a.jsonl",
            r"C:\data-2\sessions\a.jsonl",
            r"C:\data\sessions\A.jsonl",
            r"C:\data\sessions\b.jsonl.zst",
            r"C:data\sessions\a.jsonl",
            r"\\.\C:\data\sessions\a.jsonl",
        ] {
            assert!(!same_storage_path(head, Path::new(other)), "{other}");
        }
        assert!(!same_storage_path(
            Path::new(r"\\?\UNC\host\share\a.jsonl"),
            Path::new(r"\\host\other\a.jsonl"),
        ));
        assert!(!same_storage_path(
            Path::new(r"\\?\C:\data.\a.jsonl"),
            Path::new(r"C:\data.\a.jsonl"),
        ));
    }
}
