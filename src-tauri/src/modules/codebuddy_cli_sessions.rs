//! Index only official CLI project transcripts in one managed home. A query never
//! walks the filesystem. The per-directory and per-file stamps are checkpoints,
//! so an interrupted build can reuse the files committed before interruption.
use crate::modules::{account, codex_native_api::workbuddy_cli::accounts};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Component, Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant, UNIX_EPOCH},
};
use tokio::sync::OnceCell;

#[path = "codebuddy_cli_restore.rs"]
pub(crate) mod restore;

const MISSING: &str = "sessionMissing";
const IO: &str = "sessionReadFailed";
const HEAD: u64 = 64 * 1024;
const TAIL: u64 = 32 * 1024;
const PAGE: usize = 50;
type Result<T> = std::result::Result<T, String>;
fn io<T>(_: T) -> String {
    IO.into()
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SessionRef {
    pub project: String,
    pub session_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Session {
    #[serde(flatten)]
    key: SessionRef,
    working_dir: PathBuf,
    title: String,
    updated_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Page {
    items: Vec<Session>,
    has_more: bool,
    unavailable: usize,
    indexed: bool,
}

struct Header {
    cwd: PathBuf,
    title: String,
}

fn valid_id(value: &str) -> bool {
    value
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_:".contains(&b))
        && (!cfg!(windows) || !value.contains(':'))
}

fn projects(home: &Path) -> Result<PathBuf> {
    let root = home.join(".codebuddy").join("projects");
    if root.try_exists().map_err(io)?
        && (root.is_symlink()
            || !root
                .canonicalize()
                .map_err(io)?
                .starts_with(home.canonicalize().map_err(io)?))
    {
        return Err(IO.into());
    }
    Ok(root)
}

fn short_title(value: &str) -> String {
    value
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .chars()
        .take(160)
        .collect()
}

fn header(path: &Path, id: &str) -> Result<Option<Header>> {
    // Avoid reading large embedded tool outputs. The prompt and project are
    // in the first records, and the CLI appends generated titles later.
    let mut f = File::open(path).map_err(io)?;
    let size = f.metadata().map_err(io)?.len();
    let mut buf = Vec::new();
    f.by_ref().take(HEAD).read_to_end(&mut buf).map_err(io)?;
    if size > HEAD {
        buf.push(b'\n');
        f.seek(SeekFrom::Start(HEAD.max(size.saturating_sub(TAIL))))
            .map_err(io)?;
        f.take(TAIL).read_to_end(&mut buf).map_err(io)?;
    }
    let mut cwd = None;
    let mut prompt = None;
    let mut title = None;
    for line in buf.split(|b| *b == b'\n') {
        let Ok(row) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if row["sessionId"].as_str() != Some(id) {
            continue;
        }
        if let Some(dir) = row["cwd"]
            .as_str()
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            cwd.get_or_insert(dir);
        }
        match row["type"].as_str() {
            Some("message") if row["role"] == "user" && prompt.is_none() => {
                let content = &row["content"];
                let text = content.as_str().or_else(|| {
                    content
                        .as_array()?
                        .iter()
                        .find(|v| v["type"] == "input_text" || v["type"] == "text")?["text"]
                        .as_str()
                });
                prompt = Some(short_title(text.unwrap_or("")));
            }
            Some("ai-title" | "custom-title") => {
                if let Some(value) = row["customTitle"]
                    .as_str()
                    .or_else(|| row["aiTitle"].as_str())
                {
                    title = Some(short_title(value));
                }
            }
            _ => (),
        }
    }
    Ok(match (cwd, title.filter(|s| !s.is_empty()).or(prompt)) {
        (Some(cwd), Some(title)) => Some(Header { cwd, title }),
        _ => None, // e.g. an empty metadata file from a credit check
    })
}

// Always re-read the selected account's own transcript, including on replay
// of a copied terminal command. Never trust a project path supplied by a view.
pub(crate) fn verify(home: &Path, key: &SessionRef) -> Result<PathBuf> {
    let mut parts = Path::new(&key.project).components();
    if !matches!(parts.next(), Some(Component::Normal(_)))
        || parts.next().is_some()
        || key.project.contains(['/', '\\'])
        || !valid_id(&key.session_id)
    {
        return Err(MISSING.into());
    }
    let root = projects(home)?;
    let dir = root.join(&key.project);
    let path = dir.join(format!("{}.jsonl", key.session_id));
    if !path.is_file()
        || dir.is_symlink()
        || path.is_symlink()
        || !path
            .canonicalize()
            .map_err(io)?
            .starts_with(root.canonicalize().map_err(io)?)
    {
        return Err(MISSING.into());
    }
    Ok(header(&path, &key.session_id)?.ok_or(MISSING)?.cwd)
}

struct Catalog {
    db: Connection,
    root: PathBuf,
}

fn stamp(meta: &fs::Metadata) -> Result<i64> {
    Ok(meta
        .modified()
        .map_err(io)?
        .duration_since(UNIX_EPOCH)
        .map_err(io)?
        .as_nanos() as i64)
}

impl Catalog {
    fn open(data: &Path, home: &Path, id: &str) -> Result<Self> {
        let root = projects(home)?;
        let key = format!("{:x}", Sha256::digest(format!("{id}\0{}", home.display())));
        let dir = data.join("codebuddy-cli").join("session-index");
        fs::create_dir_all(&dir).map_err(io)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(io)?;
        }
        let db = Connection::open(dir.join(format!("{key}.sqlite"))).map_err(io)?;
        db.busy_timeout(Duration::from_secs(2)).map_err(io)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS project_v1 (name TEXT PRIMARY KEY, stamp INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS transcript_v1 (
               project TEXT NOT NULL, sid TEXT NOT NULL, stamp INTEGER NOT NULL,
               size INTEGER NOT NULL, cwd TEXT, title TEXT, PRIMARY KEY(project,sid)
             );
             CREATE INDEX IF NOT EXISTS recent_v1 ON transcript_v1(stamp DESC, project, sid)
               WHERE cwd IS NOT NULL;
             CREATE INDEX IF NOT EXISTS pending_v1 ON transcript_v1(stamp DESC, project, sid)
               WHERE cwd IS NULL;
             CREATE INDEX IF NOT EXISTS project_dirs_v2 ON transcript_v1(project,cwd) WHERE cwd IS NOT NULL;
             CREATE TABLE IF NOT EXISTS workspace_v2 (
               project TEXT NOT NULL, cwd TEXT NOT NULL, usable INTEGER NOT NULL, PRIMARY KEY(project,cwd)
             );
             CREATE INDEX IF NOT EXISTS availability_v2 ON workspace_v2(usable,project,cwd);",
        )
        .map_err(io)?;
        Ok(Self { db, root })
    }

    fn list(&self, search: &str, page: u32, unavailable_only: bool) -> Result<Page> {
        let unavailable = self
            .db
            .query_row(
                "SELECT count(*) FROM workspace_v2 JOIN transcript_v1 USING (project,cwd)
             WHERE usable=0 AND cwd IS NOT NULL",
                [],
                |row| row.get::<_, usize>(0),
            )
            .map_err(io)?;
        let mut statement = self
            .db
            .prepare(
                "SELECT project,sid,cwd,title,stamp FROM transcript_v1 JOIN workspace_v2 USING (project,cwd)
             WHERE cwd IS NOT NULL AND usable=?4
             AND (?1='' OR instr(lower(title), ?1)>0 OR instr(lower(cwd), ?1)>0 OR sid=?1)
             ORDER BY stamp DESC,project,sid LIMIT ?2 OFFSET ?3",
            )
            .map_err(io)?;
        let mut items = statement
            .query_map(
                params![
                    search.trim().to_lowercase(),
                    PAGE + 1,
                    u64::from(page) * PAGE as u64,
                    !unavailable_only
                ],
                |r| {
                    Ok(Session {
                        key: SessionRef {
                            project: r.get(0)?,
                            session_id: r.get(1)?,
                        },
                        working_dir: PathBuf::from(r.get::<_, String>(2)?),
                        title: r.get(3)?,
                        updated_at: r.get::<_, i64>(4)? / 1_000_000,
                    })
                },
            )
            .map_err(io)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(io)?;
        let has_more = items.len() > PAGE;
        items.truncate(PAGE);
        let indexed = self
            .db
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .map_err(io)?
            == 2;
        Ok(Page {
            items,
            unavailable,
            has_more,
            indexed,
        })
    }

    fn file(&self, project: &str, sid: &str, path: &Path) -> Result<()> {
        let meta = fs::symlink_metadata(path).map_err(io)?;
        if !meta.is_file() {
            return Ok(());
        }
        let time = stamp(&meta)?;
        let same = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM transcript_v1 WHERE project=?1 AND sid=?2 AND stamp=?3 AND size=?4)",
            params![project,sid,time,meta.len()], |r| r.get::<_,bool>(0)).map_err(io)?;
        if same {
            return Ok(());
        }
        let h = header(path, sid)?;
        let after = fs::symlink_metadata(path).map_err(io)?;
        if !after.is_file() || after.len() != meta.len() || stamp(&after)? != time {
            return Err(IO.into());
        }
        self.db
            .execute(
                "INSERT OR REPLACE INTO transcript_v1 VALUES (?1,?2,?3,?4,?5,?6)",
                params![
                    project,
                    sid,
                    time,
                    meta.len(),
                    h.as_ref().map(|s| s.cwd.to_string_lossy()),
                    h.as_ref().map(|s| &s.title)
                ],
            )
            .map_err(io)?;
        Ok(())
    }

    fn update_dir(&self, name: &str, path: &Path, budget: &mut Budget) -> Result<()> {
        let before = stamp(&fs::metadata(path).map_err(io)?)?;
        self.db.execute("DELETE FROM seen_files", []).map_err(io)?;
        for entry in fs::read_dir(path).map_err(io)? {
            budget.step()?;
            let entry = entry.map_err(io)?;
            if !entry.file_type().map_err(io)?.is_file() {
                continue;
            }
            let file = entry.file_name();
            let Some(sid) = file
                .to_str()
                .and_then(|s| s.strip_suffix(".jsonl"))
                .filter(|s| valid_id(s))
            else {
                continue;
            };
            self.file(name, sid, &entry.path())?;
            self.db
                .execute("INSERT INTO seen_files VALUES (?1)", [sid])
                .map_err(io)?;
        }
        if before != stamp(&fs::metadata(path).map_err(io)?)? {
            return Err(IO.into());
        }
        // Only discard obsolete projections after a complete enumeration.
        self.prune(
            "project=?1 AND sid NOT IN (SELECT sid FROM seen_files)",
            Some(name),
            budget,
        )?;
        self.db
            .execute(
                "INSERT OR REPLACE INTO project_v1 VALUES (?1,?2)",
                params![name, before],
            )
            .map_err(io)?;
        Ok(())
    }

    fn prune(&self, condition: &str, value: Option<&str>, budget: &mut Budget) -> Result<()> {
        let sql = format!(
            "DELETE FROM transcript_v1 WHERE rowid IN
            (SELECT rowid FROM transcript_v1 WHERE {condition} LIMIT 64)"
        );
        while self
            .db
            .execute(&sql, rusqlite::params_from_iter(value))
            .map_err(io)?
            == 64
        {
            budget.step()?;
        }
        Ok(())
    }

    // A project can move or disappear without touching the CLI transcript.
    // Probe each distinct directory outside the read path in bounded batches.
    fn update_workspaces(&self, budget: &mut Budget) -> Result<()> {
        let mut cursor = (String::new(), String::new());
        loop {
            let rows = self.db.prepare(
                "SELECT DISTINCT project,cwd FROM transcript_v1 WHERE cwd IS NOT NULL AND (project,cwd)>(?1,?2)
                 ORDER BY project,cwd LIMIT 32"
            ).map_err(io)?.query_map(params![cursor.0,cursor.1], |row| Ok((
                row.get::<_,String>(0)?, row.get::<_,String>(1)?
            ))).map_err(io)?.collect::<rusqlite::Result<Vec<_>>>().map_err(io)?;
            if rows.is_empty() {
                break;
            }
            for (project, cwd) in rows {
                budget.step()?;
                let usable = restore::matches(Path::new(&cwd), &project);
                self.db
                    .execute(
                        "INSERT INTO workspace_v2 VALUES (?1,?2,?3) ON CONFLICT(project,cwd)
                     DO UPDATE SET usable=excluded.usable WHERE usable!=excluded.usable",
                        params![project, cwd, usable],
                    )
                    .map_err(io)?;
                cursor = (project, cwd);
            }
        }
        while self.db.execute(
            "DELETE FROM workspace_v2 WHERE rowid IN (SELECT w.rowid FROM workspace_v2 w
             WHERE NOT EXISTS (SELECT 1 FROM transcript_v1 t WHERE t.project=w.project AND t.cwd=w.cwd)
             LIMIT 32)", [],
        ).map_err(io)? == 32 { budget.step()?; }
        Ok(())
    }

    fn sync(&self, manual: bool) -> Result<()> {
        let mut budget = Budget::new();
        self.db
            .execute_batch(
                "CREATE TEMP TABLE seen_projects (name TEXT PRIMARY KEY);
            CREATE TEMP TABLE seen_files (sid TEXT PRIMARY KEY);",
            )
            .map_err(io)?;
        if !self.root.try_exists().map_err(io)?
            && self
                .db
                .query_row("SELECT EXISTS(SELECT 1 FROM project_v1)", [], |r| {
                    r.get::<_, bool>(0)
                })
                .map_err(io)?
        {
            return Err(IO.into());
        }
        if self.root.try_exists().map_err(io)? {
            for entry in fs::read_dir(&self.root).map_err(io)? {
                budget.step()?;
                let entry = entry.map_err(io)?;
                if !entry.file_type().map_err(io)?.is_dir() {
                    continue;
                }
                let name = entry.file_name().into_string().map_err(io)?;
                let previous = self
                    .db
                    .query_row("SELECT stamp FROM project_v1 WHERE name=?1", [&name], |r| {
                        r.get::<_, i64>(0)
                    })
                    .optional()
                    .map_err(io)?;
                if manual || previous != Some(stamp(&entry.metadata().map_err(io)?)?) {
                    self.update_dir(&name, &entry.path(), &mut budget)?;
                }
                self.db
                    .execute("INSERT INTO seen_projects VALUES (?1)", [&name])
                    .map_err(io)?;
            }
        }
        self.prune(
            "project NOT IN (SELECT name FROM seen_projects)",
            None,
            &mut budget,
        )?;
        self.db
            .execute(
                "DELETE FROM project_v1 WHERE name NOT IN (SELECT name FROM seen_projects)",
                [],
            )
            .map_err(io)?;
        if !manual {
            // Appending to an open file does not change its directory stamp.
            // Recheck recent rows on entry. Explicit refresh also checks older files.
            // A CLI can create an empty transcript before its first user
            // message. Such rows are deliberately not in the visible page.
            let pending = self
                .db
                .prepare(
                    "SELECT project,sid FROM transcript_v1 WHERE cwd IS NULL
                 ORDER BY stamp DESC,project,sid LIMIT ?1",
                )
                .map_err(io)?
                .query_map([PAGE], |r| {
                    Ok(SessionRef {
                        project: r.get(0)?,
                        session_id: r.get(1)?,
                    })
                })
                .map_err(io)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(io)?;
            let recent = self.db.prepare(
                "SELECT project,sid FROM transcript_v1 WHERE cwd IS NOT NULL ORDER BY stamp DESC,project,sid LIMIT ?1"
            ).map_err(io)?.query_map([PAGE], |r| Ok(SessionRef{
                project:r.get(0)?,session_id:r.get(1)?,
            })).map_err(io)?.collect::<rusqlite::Result<Vec<_>>>().map_err(io)?.into_iter();
            for key in recent.chain(pending) {
                budget.step()?;
                let path = self
                    .root
                    .join(&key.project)
                    .join(format!("{}.jsonl", key.session_id));
                self.file(&key.project, &key.session_id, &path)?;
            }
        }
        self.update_workspaces(&mut budget)?;
        self.db
            .execute_batch(
                "PRAGMA user_version=2; DROP TABLE seen_files; DROP TABLE seen_projects;",
            )
            .map_err(io)
    }
}

struct Budget {
    start: Instant,
    batch: Instant,
    count: u32,
}
impl Budget {
    fn new() -> Self {
        Self {
            start: Instant::now(),
            batch: Instant::now(),
            count: 0,
        }
    }
    fn step(&mut self) -> Result<()> {
        if self.start.elapsed() > Duration::from_secs(90) {
            return Err("sessionTimeout".into());
        }
        self.count += 1;
        if self.count >= 16 || self.batch.elapsed() >= Duration::from_millis(25) {
            std::thread::sleep(Duration::from_millis(5));
            self.batch = Instant::now();
            self.count = 0;
        }
        Ok(())
    }
}

fn open(id: &str) -> Result<Catalog> {
    Catalog::open(&account::get_data_dir()?, &accounts::home(id)?, id)
}

pub(crate) async fn list(id: String, search: String, page: u32, unavailable: bool) -> Result<Page> {
    tokio::task::spawn_blocking(move || open(&id)?.list(&search, page, unavailable))
        .await
        .map_err(io)?
}

type Scan = OnceCell<Result<()>>;
static SCANS: LazyLock<Mutex<HashMap<String, Arc<Scan>>>> = LazyLock::new(Default::default);

pub(crate) async fn sync(id: String, manual: bool) -> Result<()> {
    let current = SCANS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(id.clone())
        .or_default()
        .clone();
    let result = current
        .get_or_init(|| async {
            let owner = id.clone();
            tokio::task::spawn_blocking(move || open(&owner)?.sync(manual))
                .await
                .map_err(io)?
        })
        .await
        .clone();
    let mut scans = SCANS.lock().unwrap_or_else(|e| e.into_inner());
    if scans.get(&id).is_some_and(|s| Arc::ptr_eq(s, &current)) {
        scans.remove(&id);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn user(cwd: &Path, id: &str, text: &str) -> String {
        serde_json::json!({"type":"message","role":"user","cwd":cwd,"sessionId":id,
            "content":[{"type":"input_text","text":text}]})
        .to_string()
            + "\n"
    }

    #[test]
    fn codebuddy_cli_sessions_page_and_resume_are_scoped_to_project_and_home() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("account-a");
        let other = root.path().join("account-b");
        let cwd = root.path().join("test dir");
        fs::create_dir_all(&cwd).unwrap();
        let dir = projects(&home).unwrap().join(restore::key(&cwd).unwrap());
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(projects(&other).unwrap().join("project")).unwrap();
        for n in 0..=PAGE {
            let sid = format!("session-{n}");
            fs::write(
                dir.join(format!("{sid}.jsonl")),
                user(&cwd, &sid, &format!("hello {n}")),
            )
            .unwrap();
        }
        fs::write(dir.join("empty.jsonl"), "{\"type\":\"session-meta\"}\n").unwrap();
        fs::write(dir.join("mismatch.jsonl"), user(&cwd, "wrong", "invalid")).unwrap();
        let db = Catalog::open(root.path(), &home, "a").unwrap();
        assert!(!db.list("", 0, false).unwrap().indexed);
        db.sync(false).unwrap();
        let page = db.list("", 0, false).unwrap();
        assert!(page.has_more && page.indexed);
        assert_eq!(page.items.len(), PAGE);
        assert_eq!(db.list("", 1, false).unwrap().items.len(), 1);
        assert!(Catalog::open(root.path(), &other, "b")
            .unwrap()
            .list("", 0, false)
            .unwrap()
            .items
            .is_empty());
        let key = &page.items[0].key;
        assert_eq!(verify(&home, key).unwrap(), cwd);
        assert!(verify(&other, key).is_err());
        for id in ["../session-0", "-foo", "mismatch", "empty"] {
            assert!(verify(
                &home,
                &SessionRef {
                    session_id: id.into(),
                    ..key.clone()
                }
            )
            .is_err());
        }
        assert!(verify(
            &home,
            &SessionRef {
                project: "..".into(),
                ..key.clone()
            }
        )
        .is_err());
        let path = dir.join(format!("{}.jsonl", key.session_id));
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(&vec![b'x'; 1024 * 1024]).unwrap();
        writeln!(file,"\n{}",serde_json::json!({"sessionId":key.session_id, "type":"ai-title","aiTitle":"CLI Summary"})).unwrap();
        db.sync(false).unwrap();
        assert_eq!(
            db.list("summary", 0, false).unwrap().items[0].title,
            "CLI Summary"
        );
        assert_eq!(db.list("test dir", 1, false).unwrap().items.len(), 1);
        fs::remove_file(&path).unwrap();
        assert!(verify(&home, key).is_err());
        db.sync(true).unwrap();
        assert!(db.list("summary", 0, false).unwrap().items.is_empty());
        fs::remove_dir_all(&dir).unwrap();
        db.sync(false).unwrap();
        assert!(db.list("", 0, false).unwrap().items.is_empty());
    }

    #[test]
    fn codebuddy_cli_unavailable_dirs_are_separate_and_can_resume_after_recovery() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("profile");
        let old = root.path().join("removed");
        let new = root.path().join("new");
        fs::create_dir(&old).unwrap();
        fs::create_dir(&new).unwrap();
        let dir = projects(&home).unwrap().join(restore::key(&old).unwrap());
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.jsonl");
        fs::write(&path, user(&old, "test", "detached")).unwrap();
        let db = Catalog::open(root.path(), &home, "a").unwrap();
        db.sync(false).unwrap();
        assert_eq!(db.list("", 0, false).unwrap().items.len(), 1);
        fs::remove_dir(&old).unwrap();
        db.sync(false).unwrap();
        let current = db.list("", 0, false).unwrap();
        assert!(current.items.is_empty());
        assert_eq!(current.unavailable, 1);
        let recovery = db.list("detached", 0, true).unwrap();
        assert_eq!(recovery.items.len(), 1);
        let target = restore::copy_into(&home, &recovery.items[0].key, &new).unwrap();
        db.sync(false).unwrap();
        let current = db.list("", 0, false).unwrap();
        assert_eq!(current.items.len(), 1);
        assert_eq!(current.items[0].key, target);
        assert_eq!(
            current.items[0].working_dir,
            restore::canonical(&new).unwrap()
        );
        assert_eq!(current.unavailable, 1);
        fs::create_dir(&old).unwrap();
        db.sync(false).unwrap();
        let current = db.list("", 0, false).unwrap();
        assert_eq!(current.items.len(), 2);
        assert_eq!(current.unavailable, 0);
    }

    #[test]
    fn codebuddy_cli_discovers_an_append_to_a_previously_empty_transcript() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("isolated");
        let dir = projects(&home)
            .unwrap()
            .join(restore::key(root.path()).unwrap());
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("pending.jsonl");
        fs::write(&file, "{\"type\":\"session-meta\"}\n").unwrap();
        let db = Catalog::open(root.path(), &home, "a").unwrap();
        db.sync(false).unwrap();
        assert!(db.list("", 0, false).unwrap().items.is_empty());
        let mut writer = fs::OpenOptions::new().append(true).open(&file).unwrap();
        writer
            .write_all(user(root.path(), "pending", "new prompt").as_bytes())
            .unwrap();
        db.sync(false).unwrap();
        assert_eq!(db.list("new prompt", 0, false).unwrap().items.len(), 1);
    }

    #[test]
    fn codebuddy_cli_catalog_recovers_from_interruption_and_a_missing_projects_root() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("isolated");
        let dir = projects(&home)
            .unwrap()
            .join(restore::key(root.path()).unwrap());
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abc.jsonl");
        fs::write(&file, user(root.path(), "abc", "first")).unwrap();
        let open_db = || Catalog::open(root.path(), &home, "a").unwrap();
        let db = open_db();
        db.file(&restore::key(root.path()).unwrap(), "abc", &file)
            .unwrap();
        drop(db);
        let db = open_db();
        assert!(!db.list("", 0, false).unwrap().indexed);
        db.sync(false).unwrap();
        assert_eq!(db.list("", 0, false).unwrap().items.len(), 1);
        db.db
            .execute_batch(
                "CREATE TRIGGER fail_reindex BEFORE INSERT ON transcript_v1
            BEGIN SELECT RAISE(FAIL,'unexpected reparse'); END;",
            )
            .unwrap();
        db.sync(true).unwrap();
        fs::rename(db.root.clone(), home.join("away")).unwrap();
        assert!(db.sync(false).is_err());
        assert_eq!(db.list("", 0, false).unwrap().items.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn codebuddy_cli_session_links_do_not_cross_homes() {
        let root = tempfile::tempdir().unwrap();
        let base = projects(root.path()).unwrap();
        let outside = root.path().join("other");
        fs::create_dir_all(&base).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("id.jsonl"), user(root.path(), "id", "other")).unwrap();
        std::os::unix::fs::symlink(&outside, base.join("project")).unwrap();
        let key = SessionRef {
            project: "project".into(),
            session_id: "id".into(),
        };
        assert!(verify(root.path(), &key).is_err());
        let db = Catalog::open(root.path(), root.path(), "self").unwrap();
        db.sync(false).unwrap();
        assert!(db.list("", 0, false).unwrap().items.is_empty());
    }

    #[test]
    #[ignore = "use a temporary catalog for one explicitly approved personal account"]
    fn codebuddy_cli_sessions_live_one_account_only() -> Result<()> {
        if std::env::var("COCKPIT_CLI_SESSION_TEST").as_deref() != Ok("one-personal-home") {
            return Err("no approval".into());
        }
        let [account]: [accounts::Account; 1] = accounts::list()?
            .try_into()
            .map_err(|_| "single account required")?;
        let root = tempfile::tempdir().map_err(io)?;
        let home = accounts::home(&account.id)?;
        let db = Catalog::open(root.path(), &home, &account.id)?;
        db.sync(true)?;
        let page = db.list("", 0, false)?;
        let archived = db.list("", 0, true)?.items;
        eprintln!(
            "CLI_SESSIONS rows={} unavailable={} recoverable={}",
            page.items.len(),
            page.unavailable,
            archived
                .iter()
                .filter(|s| verify(&home, &s.key).is_ok())
                .count()
        );
        let rows = page.items;
        let matched = rows
            .iter()
            .filter(|s| verify(&home, &s.key).as_ref().ok() == Some(&s.working_dir))
            .count();
        eprintln!(
            "CLI_SESSIONS rows={} verified={} titles={}",
            rows.len(),
            matched,
            rows.iter().filter(|s| !s.title.is_empty()).count()
        );
        assert_eq!(rows.len(), matched);
        assert!(matched >= 2);
        Ok(())
    }
}
