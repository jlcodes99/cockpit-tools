//! Only a completed session in the same caller/thread may change accounts.
//! Copy the native transcript, never the profile, tokens, settings or MCP state.
//! The old process has exited. Keep its files intact until the new turn commits.
use super::*;
use std::{fs, io};

pub(super) fn profile_key(account: &str) -> &str {
    account
        .strip_prefix("antigravity-oauth:")
        .unwrap_or(account)
}

fn regular(path: &Path) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(meta) => Ok(meta.is_file() && meta.len() != 0),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn directory(path: &Path) -> io::Result<()> {
    if !path.symlink_metadata()?.is_dir() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

fn copy_artifacts(source: &Path, target: &Path, start: Instant) -> io::Result<()> {
    directory(source)?;
    fs::create_dir_all(target)?;
    for child in fs::read_dir(source)? {
        if start.elapsed() > Duration::from_secs(10) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let child = child?;
        let kind = child.file_type()?;
        let dest = target.join(child.file_name());
        if kind.is_dir() {
            copy_artifacts(&child.path(), &dest, start)?;
        } else if kind.is_file() {
            fs::copy(child.path(), dest)?;
        }
    }
    Ok(())
}

fn stage(
    source: &Path,
    staging: &Path,
    id: &str,
    ag: bool,
    fixture: bool,
) -> io::Result<Vec<PathBuf>> {
    directory(source)?;
    #[cfg(test)]
    if fixture {
        fs::copy(
            source.join("fixture-session.json"),
            staging.join("fixture-session.json"),
        )?;
        return Ok(vec!["fixture-session.json".into()]);
    }
    let _ = fixture;
    // IDs are filenames issued by the native process. Do not interpret a
    // malformed checkpoint as a path.
    if uuid::Uuid::parse_str(id).is_err() || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut paths = Vec::new();
    if ag {
        let base = source.join("antigravity-acp");
        directory(&base)?;
        directory(&base.join("conversations"))?;
        let rel = PathBuf::from("antigravity-acp/conversations").join(format!("{id}.db"));
        let db = source.join(&rel);
        if !regular(&db)? {
            return Err(io::ErrorKind::NotFound.into());
        }
        fs::create_dir_all(staging.join(rel.parent().unwrap()))?;
        // A stopped CLI can leave committed steps in the SQLite WAL.
        let source_db =
            rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(io::Error::other)?;
        source_db
            .backup(rusqlite::DatabaseName::Main, staging.join(&rel), None)
            .map_err(io::Error::other)?;
        // The backup is self-contained. A WAL left by a previous run of the
        // destination account must never be applied to the replacement DB.
        paths.push(rel);
        let brain = PathBuf::from("antigravity-acp/brain").join(id);
        if source.join(&brain).try_exists()? {
            directory(&base.join("brain"))?;
            copy_artifacts(&source.join(&brain), &staging.join(&brain), Instant::now())?;
        }
        paths.push(brain);
    } else {
        let projects = source.join("projects");
        directory(&projects)?;
        for project in fs::read_dir(projects)? {
            let project = project?;
            if !project.file_type()?.is_dir() {
                continue;
            }
            let dir = PathBuf::from("projects").join(project.file_name());
            let transcript = dir.join(format!("{id}.jsonl"));
            if !regular(&source.join(&transcript))? {
                continue;
            }
            fs::create_dir_all(staging.join(&dir))?;
            for rel in [transcript, dir.join(format!("{id}.meta.json"))] {
                if regular(&source.join(&rel))? {
                    fs::copy(source.join(&rel), staging.join(&rel))?;
                }
                paths.push(rel);
            }
            let children = dir.join(id);
            if source.join(&children).try_exists()? {
                copy_artifacts(
                    &source.join(&children),
                    &staging.join(&children),
                    Instant::now(),
                )?;
            }
            paths.push(children);
            break;
        }
    }
    if paths.is_empty() {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(paths)
}

fn publish(stage: &TempDir, target: &Path, paths: &[PathBuf]) -> io::Result<()> {
    // All intermediate directories must remain inside this private profile.
    for relative in paths {
        let mut parent = target.to_path_buf();
        for part in relative.parent().unwrap().iter() {
            parent.push(part);
            if !parent.try_exists()? {
                fs::create_dir(&parent)?;
            }
            directory(&parent)?;
        }
    }
    let mut moved = Vec::new();
    let mut changes = vec![];
    for (i, rel) in paths.iter().enumerate() {
        if rel.extension().is_some_and(|ext| ext == "db") {
            for extension in ["db-wal", "db-shm", "db-journal"] {
                changes.push((rel.with_extension(extension), false));
            }
        }
        // The main DB or JSONL is mandatory. Missing auxiliary files mean
        // any stale counterpart from this session must be retired too.
        changes.push((rel.clone(), i == 0 || stage.path().join(rel).try_exists()?));
    }
    for (n, (rel, replace)) in changes.iter().enumerate() {
        let destination = target.join(rel);
        let old = stage.path().join(format!("old-{n}"));
        let result = (|| -> io::Result<()> {
            if destination.try_exists()? {
                fs::rename(&destination, &old)?;
            }
            moved.push((destination.clone(), old));
            if *replace {
                fs::rename(stage.path().join(rel), destination)?;
            }
            Ok(())
        })();
        if let Err(err) = result {
            for (dest, old) in moved.into_iter().rev() {
                let _ = fs::rename(&dest, stage.path().join(uuid::Uuid::new_v4().to_string()));
                if old.exists() {
                    let _ = fs::rename(old, dest);
                }
            }
            return Err(err);
        }
    }
    Ok(())
}

pub(super) async fn prepare(
    files: &SessionFiles,
    from: &str,
    to: &str,
    id: &str,
    ag: bool,
    fixture: bool,
) -> bool {
    let source = files.profile_root(from);
    let target = files.profile_root(to);
    let id = id.to_owned();
    let dir = files.dir.clone();
    // Stage in isolation so a cancelled turn never publishes a late copy.
    let job = tokio::task::spawn_blocking(move || -> io::Result<_> {
        let _lease = crate::modules::acp_storage::protect(&dir);
        directory(&source)?;
        let temp = tempfile::tempdir_in(dir)?;
        let paths = stage(&source.join("profile"), temp.path(), &id, ag, fixture)?;
        for p in [&target, &target.join("profile")] {
            if !p.try_exists()? {
                fs::create_dir(p)?;
            }
            directory(p)?;
        }
        Ok((temp, paths, target.join("profile")))
    });
    let ready = match tokio::time::timeout(Duration::from_secs(12), job).await {
        Ok(Ok(Ok((temp, paths, target)))) => {
            let ok = publish(&temp, &target, &paths).is_ok();
            tokio::task::spawn_blocking(move || drop(temp));
            ok
        }
        _ => false,
    };
    if !ready {
        crate::modules::logger::log_warn("ACP native session unavailable on account change, continuing with verified thread history");
    }
    ready
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn acp_native_only_moves_the_selected_workbuddy_session() {
        let tmp = tempfile::tempdir().unwrap();
        let files = SessionFiles::new(tmp.path(), "caller", "thread");
        let a = files.profile_root("a").join("profile");
        let b = files.profile_root("b").join("profile");
        let id = uuid::Uuid::new_v4().to_string();
        let project = Path::new("projects/test-workspace");
        fs::create_dir_all(a.join(project)).unwrap();
        fs::create_dir_all(b.join(project)).unwrap();
        let rel = project.join(format!("{id}.jsonl"));
        fs::write(a.join(&rel), b"native transcript").unwrap();
        fs::write(a.join(project).join("other.jsonl"), b"unrelated").unwrap();
        fs::write(a.join("settings.json"), b"source").unwrap();
        fs::write(b.join("settings.json"), b"target").unwrap();
        assert!(prepare(&files, "a", "b", &id, false, false).await);
        assert_eq!(fs::read(b.join(&rel)).unwrap(), b"native transcript");
        assert_eq!(fs::read(b.join("settings.json")).unwrap(), b"target");
        assert!(!b.join(project).join("other.jsonl").exists());
        fs::write(b.join(&rel), b"newer reply").unwrap();
        assert!(prepare(&files, "b", "a", &id, false, false).await);
        assert_eq!(fs::read(a.join(&rel)).unwrap(), b"newer reply");
        assert!(!prepare(&files, "a", "b", "../settings", false, false).await);
        assert!(
            !prepare(
                &SessionFiles::new(tmp.path(), "other", "thread"),
                "a",
                "b",
                &id,
                false,
                false
            )
            .await
        );
    }

    #[tokio::test]
    async fn acp_native_antigravity_backup_includes_wal_and_excludes_old_sidecars() {
        let tmp = tempfile::tempdir().unwrap();
        let files = SessionFiles::new(tmp.path(), "caller", "ag");
        let a = files.profile_root("a").join("profile/antigravity-acp");
        let b = files.profile_root("b").join("profile/antigravity-acp");
        let id = uuid::Uuid::new_v4().to_string();
        let rel = format!("conversations/{id}.db");
        for dir in [&a, &b] {
            fs::create_dir_all(dir.join("conversations")).unwrap();
        }
        let conn = rusqlite::Connection::open(a.join(&rel)).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE steps(idx INTEGER); INSERT INTO steps VALUES(42);").unwrap();
        fs::write(a.join("acp_token.json"), "private").unwrap();
        fs::create_dir_all(a.join("brain").join(&id)).unwrap();
        fs::write(a.join("brain").join(&id).join("note.txt"), "artifact").unwrap();
        fs::write(b.join(format!("{rel}-wal")), "obsolete").unwrap();
        assert!(prepare(&files, "a", "b", &id, true, false).await);
        assert!(!b.join(format!("{rel}-wal")).exists());
        assert!(!b.join("acp_token.json").exists());
        assert!(b.join("brain").join(&id).join("note.txt").is_file());
        let db = rusqlite::Connection::open(b.join(rel)).unwrap();
        assert_eq!(
            db.query_row("SELECT idx FROM steps", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            42
        );
    }

    #[test]
    fn acp_native_failed_publish_restores_the_existing_db_and_wal() {
        let tmp = tempfile::tempdir().unwrap();
        let staged = tempfile::tempdir_in(tmp.path()).unwrap();
        for name in ["file.db", "file.db-wal"] {
            fs::write(tmp.path().join(name), name).unwrap();
        }
        assert!(publish(&staged, tmp.path(), &[PathBuf::from("file.db")]).is_err());
        for name in ["file.db", "file.db-wal"] {
            assert_eq!(fs::read_to_string(tmp.path().join(name)).unwrap(), name);
        }
    }
}
