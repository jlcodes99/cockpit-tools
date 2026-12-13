//! Read the indexed head of one logical thread. A fork may reference a
//! different physical rollout; only its frozen prefix belongs to the child.
use super::{unavailable, ServiceError};
use crate::modules::{
    codex_history_projection_repair::rollout_file_ids, codex_session_rollout_reader as reader,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, ServiceError>;
const MAX_HISTORY: usize = super::super::stream_recovery::MAX_CAPTURED_BODY_BYTES;
pub(super) const MAX_SCAN: usize = 128 * 1024 * 1024;

#[derive(Deserialize)]
struct Cutoff {
    thread_id: Uuid,
    end_ordinal_exclusive: u64,
    end_byte_offset: u64,
}

struct Segment {
    path: PathBuf,
    end: Option<Cutoff>,
}

struct Source {
    home: PathBuf,
    index: Connection,
    deadline: Instant,
}

pub(super) fn active_path(home: &Path, thread: Uuid) -> Option<PathBuf> {
    let source = Source::open(home).ok()??;
    let path = source.indexed(thread).ok()??;
    (path.starts_with(source.home.join("sessions")) && !reader::is_compressed(&path)).then_some(path)
}

impl Source {
    fn open(home: &Path) -> Result<Option<Self>> {
        let home = match home.canonicalize() {
            Ok(home) => home,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(unavailable()),
        };
        let Some(db) = [
            home.join("sqlite/state_5.sqlite"),
            home.join("state_5.sqlite"),
        ]
        .into_iter()
        .find(|path| path.is_file()) else {
            return Ok(None);
        };
        if !db
            .canonicalize()
            .map_err(|_| unavailable())?
            .starts_with(&home)
        {
            return Err(unavailable());
        }
        let index = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| unavailable())?;
        index
            .busy_timeout(Duration::from_millis(100))
            .map_err(|_| unavailable())?;
        index
            .execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")
            .map_err(|_| unavailable())?;
        Ok(Some(Self {
            home,
            index,
            deadline: Instant::now() + Duration::from_secs(3),
        }))
    }

    fn indexed(&self, thread: Uuid) -> Result<Option<PathBuf>> {
        let path: Option<String> = self
            .index
            .query_row(
                "SELECT rollout_path FROM threads WHERE id=?1",
                [thread.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| unavailable())?;
        let Some(path) = path else { return Ok(None) };
        let mut path = self.home.join(path);
        if !path.exists() {
            if reader::is_compressed(&path) {
                path.set_extension("");
            } else {
                path.as_mut_os_string().push(".zst");
            }
        }
        self.checked_path(path, Some(thread), None).map(Some)
    }

    fn checked_path(
        &self,
        path: PathBuf,
        logical: Option<Uuid>,
        physical: Option<Uuid>,
    ) -> Result<PathBuf> {
        let path = path.canonicalize().map_err(|_| unavailable())?;
        if !path.is_file()
            || !["sessions", "archived_sessions"]
                .iter()
                .any(|folder| path.starts_with(self.home.join(folder)))
        {
            return Err(unavailable());
        }
        let (owner, id) = rollout_file_ids(&path).ok_or_else(unavailable)?;
        if logical.is_some_and(|expected| expected.to_string() != owner)
            || physical.is_some_and(|expected| expected.to_string() != id)
        {
            return Err(unavailable());
        }
        Ok(path)
    }

    fn parent(&self, id: Uuid, child: &Path) -> Result<PathBuf> {
        if let Some(path) = self.indexed(id)? {
            if rollout_file_ids(&path).is_some_and(|(_, p)| p == id.to_string()) {
                return Ok(path);
            }
        }
        // After a revert the DB points to the new head, while history_base
        // references the previous physical UUID. Check only matching filenames
        // in the child's directory, the UUIDv7 date and the archive directory.
        let mut dirs = vec![child.parent().ok_or_else(unavailable)?.to_owned()];
        if let Some(timestamp) = id.get_timestamp() {
            let (seconds, nanos) = timestamp.to_unix();
            if let Some(date) = chrono::DateTime::from_timestamp(seconds as i64, nanos) {
                for shift in [0, -1, 1] {
                    let day = date + chrono::Duration::days(shift);
                    dirs.push(
                        self.home
                            .join("sessions")
                            .join(day.format("%Y/%m/%d").to_string()),
                    );
                }
            }
        }
        dirs.push(self.home.join("archived_sessions"));
        let mut seen = HashSet::new();
        let suffix = format!("-{id}.jsonl");
        let physical = format!("_{id}.jsonl");
        let mut found: Option<PathBuf> = None;
        for dir in dirs {
            let Ok(dir) = dir.canonicalize() else {
                continue;
            };
            if !dir.starts_with(&self.home) || !seen.insert(dir.clone()) {
                continue;
            }
            for entry in fs::read_dir(dir).map_err(|_| unavailable())? {
                if Instant::now() > self.deadline {
                    return Err(unavailable());
                }
                let entry = entry.map_err(|_| unavailable())?;
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                let stem = name.strip_suffix(".zst").unwrap_or(name);
                if !(stem.ends_with(&suffix) || stem.ends_with(&physical)) {
                    continue;
                }
                let path = self.checked_path(entry.path(), None, Some(id))?;
                if let Some(current) = &found {
                    if !reader::same_storage_path(current, &path) {
                        return Err(unavailable());
                    }
                    if reader::is_compressed(&path) {
                        continue;
                    }
                }
                found = Some(path);
            }
        }
        found.ok_or_else(unavailable)
    }

    fn segments(&self, mut path: PathBuf) -> Result<Vec<Segment>> {
        let mut seen = HashSet::new();
        let mut segments = Vec::new();
        let mut end = None;
        loop {
            let (logical, physical) = rollout_file_ids(&path).ok_or_else(unavailable)?;
            if !seen.insert(physical) || Instant::now() > self.deadline {
                return Err(unavailable());
            }
            let mut meta = reader::metadata(&path)
                .map_err(|_| unavailable())?
                .ok_or_else(unavailable)?;
            let payload = meta
                .get_mut("payload")
                .and_then(Value::as_object_mut)
                .ok_or_else(unavailable)?;
            if payload.get("id").and_then(Value::as_str) != Some(&logical) {
                return Err(unavailable());
            }
            let base = payload.remove("history_base").unwrap_or(Value::Null);
            if (end.is_some() || !base.is_null())
                && payload.get("history_mode").and_then(Value::as_str) != Some("paginated")
            {
                return Err(unavailable());
            }
            segments.push(Segment {
                path: path.clone(),
                end,
            });
            if base.is_null() {
                break;
            }
            let cutoff: Cutoff = serde_json::from_value(base).map_err(|_| unavailable())?;
            if cutoff.end_ordinal_exclusive == 0 || cutoff.end_byte_offset == 0 {
                return Err(unavailable());
            }
            path = self.parent(cutoff.thread_id, &path)?;
            end = Some(cutoff);
        }
        segments.reverse();
        Ok(segments)
    }
}

enum Record {
    Item(Value),
    Replace(Vec<Value>),
    Summary(String),
}

// Keep turn boundaries until all rollbacks are applied. Otherwise a removed
// turn's compaction could replace the surviving branch with its own summary.
#[derive(Default)]
struct History {
    records: Vec<Record>,
    ends: Vec<usize>,
    started: Option<String>,
    last_response: Option<String>,
    complete_response: Option<String>,
    scanned: usize,
    retained: usize,
}

impl History {
    fn commit(&mut self) {
        if self.ends.last().copied().unwrap_or(0) < self.records.len() {
            self.ends.push(self.records.len());
            self.complete_response = self.last_response.take();
        }
        self.started = None;
    }

    fn push(&mut self, record: Record, bytes: usize) -> Result<()> {
        self.retained += bytes;
        if self.retained > MAX_HISTORY {
            return Err(unavailable());
        }
        self.records.push(record);
        Ok(())
    }

    fn record(&mut self, mut line: Value, bytes: usize, current: Option<&str>) -> Result<bool> {
        let payload = line.get_mut("payload").ok_or_else(unavailable)?.take();
        let turn = payload.get("turn_id").and_then(Value::as_str);
        let kind = line["type"].as_str().ok_or_else(unavailable)?;
        match kind {
            "event_msg" => match payload["type"].as_str() {
                Some("task_started" | "turn_started") => {
                    if current.is_some() && turn == current {
                        return Ok(false);
                    }
                    self.started = Some(turn.unwrap_or_default().into());
                }
                Some("task_complete" | "turn_complete" | "turn_aborted") => {
                    if turn.is_some()
                        && self
                            .started
                            .as_deref()
                            .is_some_and(|v| !v.is_empty() && Some(v) != turn)
                    {
                        return Err(unavailable());
                    }
                    self.commit();
                }
                Some("thread_rolled_back") => {
                    let count = payload["num_turns"].as_u64().ok_or_else(unavailable)? as usize;
                    self.ends.truncate(self.ends.len().saturating_sub(count));
                    self.records
                        .truncate(self.ends.last().copied().unwrap_or_default());
                    self.complete_response = None;
                    self.last_response = None;
                    self.started = None;
                }
                _ => {}
            },
            "turn_context" if current.is_some() && turn == current => return Ok(false),
            "token_usage_record" => {
                self.last_response = payload["response_id"].as_str().map(str::to_owned);
            }
            "response_item"
                if matches!(
                    payload["type"].as_str(),
                    Some(
                        "message"
                            | "function_call"
                            | "function_call_output"
                            | "custom_tool_call"
                            | "custom_tool_call_output"
                            | "tool_search_call"
                            | "tool_search_output"
                            | "compaction"
                    )
                ) =>
            {
                let legacy_end = self.started.is_none()
                    && payload["role"] == "assistant"
                    && payload["phase"] != "commentary";
                self.push(Record::Item(payload), bytes)?;
                // Legacy rollouts may lack explicit task_started/task_complete.
                if legacy_end {
                    self.commit();
                }
            }
            "compacted" => {
                let record = if let Some(items) = payload["replacement_history"].as_array() {
                    Record::Replace(items.clone())
                } else {
                    let summary = payload["message"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .ok_or_else(unavailable)?;
                    Record::Summary(summary.to_owned())
                };
                self.push(record, bytes)?;
                if self.started.is_none() {
                    self.commit();
                }
            }
            _ => {}
        }
        Ok(true)
    }

    fn replay(&mut self, segment: Segment, current: Option<&str>, deadline: Instant) -> Result<()> {
        let (logical, _) = rollout_file_ids(&segment.path).ok_or_else(unavailable)?;
        let mut stream = BufReader::new(reader::open(&segment.path).map_err(|_| unavailable())?);
        let mut line = Vec::new();
        let mut offset = 0;
        let mut next = None;
        let mut first = true;
        loop {
            if let Some(end) = &segment.end {
                if offset == end.end_byte_offset {
                    if next != Some(end.end_ordinal_exclusive) {
                        return Err(unavailable());
                    }
                    break;
                }
                if offset > end.end_byte_offset {
                    return Err(unavailable());
                }
            }
            if Instant::now() > deadline {
                return Err(unavailable());
            }
            line.clear();
            let count = stream
                .by_ref()
                .take(MAX_HISTORY as u64 + 1)
                .read_until(b'\n', &mut line)
                .map_err(|_| unavailable())?;
            self.scanned += count;
            if count > MAX_HISTORY || self.scanned > MAX_SCAN {
                return Err(unavailable());
            }
            if count == 0 {
                if first || segment.end.is_some() {
                    return Err(unavailable());
                }
                break;
            }
            offset += count as u64;
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let value: Value = serde_json::from_slice(&line).map_err(|_| unavailable())?;
            if segment.end.is_some() {
                let ordinal = value["ordinal"].as_u64().ok_or_else(unavailable)?;
                if next.is_some_and(|n| n != ordinal) {
                    return Err(unavailable());
                }
                next = ordinal.checked_add(1);
            }
            if first {
                if value["type"] != "session_meta" || value["payload"]["id"] != logical {
                    return Err(unavailable());
                }
                first = false;
                continue;
            }
            if !self.record(value, count, current)? {
                break;
            }
        }
        Ok(())
    }

    fn finish(mut self, prior: Option<&str>) -> Option<Vec<Value>> {
        if let (Some(expected), Some(actual)) = (prior, self.complete_response.as_deref()) {
            if actual != expected {
                return None;
            }
        }
        self.records.truncate(*self.ends.last()?);
        let mut history: Vec<Value> = Vec::new();
        for record in self.records {
            match record {
                Record::Item(item) => history.push(item),
                Record::Replace(items) => history = items,
                Record::Summary(message) => {
                    history.retain(|item| item["role"] == "user");
                    history.push(json!({"type":"message", "role":"user",
                        "content":[{"type":"input_text","text":message}]}));
                }
            }
        }
        (!history.is_empty()).then_some(history)
    }
}

pub(super) fn read(
    home: &Path,
    thread: Uuid,
    current: Option<&str>,
    prior: Option<&str>,
) -> Result<Option<Vec<Value>>> {
    let Some(source) = Source::open(home)? else {
        return Ok(None);
    };
    let Some(path) = source.indexed(thread)? else {
        return Ok(None);
    };
    let mut history = History::default();
    for segment in source.segments(path)? {
        history.replay(segment, current, source.deadline)?;
    }
    Ok(history.finish(prior))
}
