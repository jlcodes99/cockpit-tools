//! CodeBuddy Code 2.192.0 resolves --resume within the canonical working
//! directory. To recover a detached chat, fork its transcript under a new ID
//! in the same account's CLI store. Nothing is written into the user's project.
use super::{io, projects, stamp, verify, Result, SessionRef, IO, MISSING};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

const INVALID: &str = "workingDirInvalid";
const MAX_RECORD: u64 = 16 * 1024 * 1024;

pub(crate) fn canonical(cwd: &Path) -> Result<PathBuf> {
    if !cwd.is_absolute() || !cwd.is_dir() {
        return Err(INVALID.into());
    }
    let canonical = cwd.canonicalize().map_err(|_| INVALID)?;
    #[cfg(windows)]
    if let Some(path) = canonical.to_str() {
        if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
            return Ok(PathBuf::from(format!(r"\\{rest}")));
        }
        if let Some(rest) = path.strip_prefix(r"\\?\") {
            return Ok(PathBuf::from(rest));
        }
    }
    Ok(canonical)
}

// Same filename normalization as the verified package's
// compressWorkspacePathName, including the UTF-8 byte limits for long paths.
fn compressed(path: &str) -> String {
    let mut name = String::new();
    let mut separator = false;
    for ch in path.chars() {
        if matches!(ch, '/' | '\\' | ':' | '-') {
            separator = !name.is_empty();
        } else {
            if separator {
                name.push('-');
            }
            separator = false;
            name.push(ch);
        }
    }
    if name.len() <= 255 {
        return name;
    }
    let mut suffix = name
        .bytes()
        .fold(5381u32, |n, b| n.wrapping_mul(33) ^ u32::from(b));
    let mut digits = Vec::new();
    loop {
        digits.push(char::from_digit(suffix % 36, 36).unwrap());
        suffix /= 36;
        if suffix == 0 {
            break;
        }
    }
    let mut end = 180;
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name.truncate(end);
    name.push('-');
    name.extend(digits.into_iter().rev());
    name
}

pub(super) fn key(cwd: &Path) -> Result<String> {
    let key = compressed(canonical(cwd)?.to_str().ok_or(INVALID)?);
    if !matches!(
        Path::new(&key).components().next(),
        Some(Component::Normal(_))
    ) {
        return Err(INVALID.into());
    }
    Ok(key)
}

pub(crate) fn matches(cwd: &Path, project: &str) -> bool {
    key(cwd).is_ok_and(|value| value == project)
}

pub(crate) fn copy_into(
    home: &Path,
    source: &SessionRef,
    destination: &Path,
) -> Result<SessionRef> {
    let original = verify(home, source)?;
    let cwd = canonical(destination)?;
    let project = key(&cwd)?;
    let root = projects(home)?;
    let from = root
        .join(&source.project)
        .join(format!("{}.jsonl", source.session_id));
    let to = root.join(&project);
    if to.is_symlink() {
        return Err(IO.into());
    }
    fs::create_dir_all(&to).map_err(io)?;
    if to.is_symlink()
        || !to
            .canonicalize()
            .map_err(io)?
            .starts_with(root.canonicalize().map_err(io)?)
    {
        return Err(IO.into());
    }
    let mut input = BufReader::new(File::open(&from).map_err(io)?);
    let before = input.get_ref().metadata().map_err(io)?;
    let mut output = tempfile::NamedTempFile::new_in(&to).map_err(io)?;
    let id = uuid::Uuid::new_v4().to_string();
    let mut writer = std::io::BufWriter::new(&mut output);
    let mut line = Vec::new();
    let start = Instant::now();
    loop {
        if start.elapsed() > Duration::from_secs(30) {
            return Err(IO.into());
        }
        line.clear();
        let length = input
            .by_ref()
            .take(MAX_RECORD + 1)
            .read_until(b'\n', &mut line)
            .map_err(io)?;
        if length == 0 {
            break;
        }
        if length as u64 > MAX_RECORD {
            return Err(IO.into());
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let mut row: Value = serde_json::from_slice(&line).map_err(io)?;
        let fields = row.as_object_mut().ok_or(IO)?;
        if let Some(session) = fields.get_mut("sessionId") {
            if session.as_str() != Some(&source.session_id) {
                return Err(MISSING.into());
            }
            *session = Value::String(id.clone());
        }
        if let Some(dir) = fields.get_mut("cwd") {
            if dir.as_str().is_some_and(|s| Path::new(s) == original) {
                *dir = Value::String(cwd.to_str().ok_or(INVALID)?.to_owned());
            }
        }
        serde_json::to_writer(&mut writer, &row).map_err(io)?;
        writer.write_all(b"\n").map_err(io)?;
    }
    writer.flush().map_err(io)?;
    drop(writer);
    output.as_file().sync_all().map_err(io)?;
    let after = fs::symlink_metadata(&from).map_err(io)?;
    if !after.is_file()
        || before.len() != after.len()
        || stamp(&before)? != stamp(&after)?
        || !super::header(output.path(), &id)?.is_some_and(|h| h.cwd == cwd)
    {
        return Err(IO.into());
    }
    output
        .persist_noclobber(to.join(format!("{id}.jsonl")))
        .map_err(io)?;
    Ok(SessionRef {
        project,
        session_id: id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn codebuddy_cli_recovery_matches_official_directory_keys() {
        assert_eq!(compressed(r"C:\work\项目--a/b/"), "C-work-项目-a-b");
        assert_eq!(
            compressed("/private/tmp/foo.1/details"),
            "private-tmp-foo.1-details"
        );
        assert_eq!(
            compressed(&format!("/test/{}", "雪".repeat(100))),
            format!("test-{}-1vcfj26", "雪".repeat(58))
        );
    }

    #[test]
    fn codebuddy_cli_recovery_keeps_original_and_only_rewrites_record_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let dest = tmp.path().join("new project");
        let from = tmp.path().join("removed");
        let key = SessionRef {
            project: "old".into(),
            session_id: "history".into(),
        };
        let dir = projects(&home).unwrap().join(&key.project);
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&dest).unwrap();
        let file = dir.join("history.jsonl");
        let text = json!({"type":"message","role":"user","sessionId":"history","cwd":from,
            "content":[{"type":"input_text","text":"history"}],"metadata":{"cwd":from}})
        .to_string();
        fs::write(&file, &text).unwrap();
        assert!(copy_into(&home, &key, &from).is_err());
        assert!(copy_into(&tmp.path().join("unrelated"), &key, &dest).is_err());
        let new = copy_into(&home, &key, &dest).unwrap();
        assert_ne!(new.session_id, key.session_id);
        assert_eq!(verify(&home, &new).unwrap(), canonical(&dest).unwrap());
        assert!(matches(&dest, &new.project));
        let copied = projects(&home)
            .unwrap()
            .join(&new.project)
            .join(format!("{}.jsonl", new.session_id));
        let row: Value = serde_json::from_slice(&fs::read(&copied).unwrap()).unwrap();
        assert_eq!(row["content"][0]["text"], "history");
        assert_eq!(row["metadata"]["cwd"], json!(from));
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
        fs::write(&file, format!("{text}\n{{\"sessionId\":\"unrelated\"}}")).unwrap();
        assert!(copy_into(&home, &key, &dest).is_err());
        assert_eq!(fs::read_dir(copied.parent().unwrap()).unwrap().count(), 1);
    }
}
