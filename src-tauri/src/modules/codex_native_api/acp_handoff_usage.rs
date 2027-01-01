//! Request-log accounting across tool handoffs. Codex still receives the
//! original last-inference usage, independently of the local ledger.
use super::acp_usage::{add_counters, generator_usage};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Handoffs {
    reported: Value,
    from_generations: bool,
    generation_ms: u64,
    pub cursor: Option<Cursor>,
    generations: Value,
}

fn complete(v: &Value) -> bool {
    let read = v["input_tokens_details"]["cached_tokens"]
        .as_u64()
        .unwrap_or_default();
    let write = v["input_tokens_details"]["cache_write_tokens"]
        .as_u64()
        .unwrap_or_default();
    let reasoning = v["output_tokens_details"]["reasoning_tokens"]
        .as_u64()
        .unwrap_or_default();
    matches!((v["input_tokens"].as_u64(), v["output_tokens"].as_u64(), v["total_tokens"].as_u64()),
        (Some(input), Some(output), Some(total)) if input.checked_add(output) == Some(total)
        && read.checked_add(write).is_some_and(|cached| cached <= input) && reasoning <= output)
}

pub(super) fn subtract(value: &mut Value, previous: &Value) {
    for key in ["input_tokens", "output_tokens", "total_tokens"] {
        if let Some(count) = value[key].as_u64() {
            value[key] = json!(count.saturating_sub(previous[key].as_u64().unwrap_or_default()));
        }
    }
    for (group, field) in [
        ("input_tokens_details", "cached_tokens"),
        ("input_tokens_details", "cache_write_tokens"),
        ("output_tokens_details", "reasoning_tokens"),
    ] {
        if let Some(count) = value[group][field].as_u64() {
            value[group][field] =
                json!(count.saturating_sub(previous[group][field].as_u64().unwrap_or_default()));
        }
    }
}

impl Handoffs {
    pub fn record(&mut self, cursor: Cursor, sample: Value) {
        self.cursor = Some(cursor);
        add_counters(&mut self.generations, &sample);
    }

    pub fn handoff(&mut self, keyed: &Value, elapsed: Option<u64>) -> Value {
        // Both sources can describe the same step at different times. Keep
        // using the first measured source until the authoritative turn total.
        if self.reported.is_null() {
            self.from_generations = complete(&self.generations)
                && self.generations["total_tokens"]
                    .as_u64()
                    .is_some_and(|n| n > 0);
        }
        let sample = if self.from_generations {
            &self.generations
        } else {
            keyed
        };
        let mut delta = sample.clone();
        subtract(&mut delta, &self.reported);
        if !complete(&delta) || delta["total_tokens"] == 0 {
            return json!({"acp":{"tool_handoff":true}});
        }
        self.reported = sample.clone();
        if !self.from_generations {
            self.cursor = None;
        }
        if let Some(ms) = elapsed.filter(|n| *n > self.generation_ms) {
            delta["acp"]["generation_ms"] = json!(ms - self.generation_ms);
            self.generation_ms = ms;
        }
        delta
    }

    pub fn settle(&self, usage: Option<Value>) -> Option<Value> {
        let mut usage = usage?;
        let total = usage["total_tokens"].as_u64();
        subtract(&mut usage, &self.reported);
        // A corrected total cannot undo already recorded requests. If the
        // buckets disagree, retain only a proven positive remaining total.
        if let Some((now, before)) = total
            .zip(self.reported["total_tokens"].as_u64())
            .filter(|(now, before)| now < before || !complete(&usage))
        {
            let mut remainder = json!({"acp":usage.get("acp").cloned().unwrap_or(json!({}))});
            if now > before {
                remainder["total_tokens"] = json!(now - before);
            }
            usage = remainder;
        }
        if let Some(time) = usage["acp"]["generation_ms"].as_u64() {
            usage["acp"]["generation_ms"] = json!(time.saturating_sub(self.generation_ms));
        }
        Some(usage)
    }
}

// Each isolated agy session has its own DB. Anchor before session/prompt,
// never before a retry or a tool receipt, and never scan an earlier prompt.
#[derive(Clone)]
pub(super) struct Cursor {
    path: PathBuf,
    index: i64,
}

fn open(path: &Path) -> Option<Connection> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    db.busy_timeout(Duration::from_millis(30)).ok()?;
    Some(db)
}

async fn bounded<T: Send + 'static>(
    read: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    tokio::time::timeout(
        Duration::from_millis(100),
        tokio::task::spawn_blocking(read),
    )
    .await
    .ok()?
    .ok()?
}

impl Cursor {
    pub async fn start(profile: &Path, session: &str, first_prompt: bool) -> Option<Self> {
        let id = uuid::Uuid::parse_str(session).ok()?;
        let path = profile
            .join("antigravity-acp/conversations")
            .join(format!("{id}.db"));
        bounded(move || {
            // A session/new agent may create its SQLite file on first prompt.
            // A resumed session without a readable baseline is never backfilled.
            if first_prompt
                && path
                    .symlink_metadata()
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                return Some(Self { path, index: -1 });
            }
            let db = open(&path)?;
            let index = db
                .query_row("SELECT COALESCE(MAX(idx),-1) FROM gen_metadata", [], |r| {
                    r.get(0)
                })
                .ok()?;
            Some(Self { path, index })
        })
        .await
    }

    pub async fn read(mut self) -> Option<(Self, Value)> {
        bounded(move || {
            let db = open(&self.path)?;
            let mut stmt = db
                .prepare(
                    "SELECT idx,CASE WHEN length(data)<=4194304 THEN data END
                 FROM gen_metadata WHERE idx>?1 ORDER BY idx LIMIT 16",
                )
                .ok()?;
            let mut rows = stmt.query([self.index]).ok()?;
            let mut total = json!({});
            let mut bytes = 0;
            while let Some(row) = rows.next().ok()? {
                let index = row.get::<_, i64>(0).ok()?;
                let Some(data) = row.get_ref(1).ok()?.as_blob().ok() else {
                    self.index = index;
                    continue;
                };
                bytes += data.len();
                if bytes > 4 * 1024 * 1024 {
                    break;
                }
                self.index = index;
                if let Some(sample) = generator_usage(data).filter(complete) {
                    add_counters(&mut total, &sample);
                }
            }
            Some((self, total))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::super::acp_usage::TurnUsage;
    use super::*;

    #[tokio::test]
    async fn only_new_generations_on_the_same_session_are_booked_once() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("antigravity-acp/conversations");
        std::fs::create_dir_all(&dir).unwrap();
        let session = uuid::Uuid::new_v4();
        let db = Connection::open(dir.join(format!("{session}.db"))).unwrap();
        db.execute(
            "CREATE TABLE gen_metadata(idx INTEGER PRIMARY KEY,data BLOB)",
            [],
        )
        .unwrap();
        let row = [10u8, 12, 34, 10, 16, 7, 24, 10, 32, 3, 40, 13, 72, 4];
        db.execute("INSERT INTO gen_metadata VALUES (1,?1)", [&row[..]])
            .unwrap();
        assert!(Cursor::start(root.path(), "bad-id", true).await.is_none());
        let start = Cursor::start(root.path(), &session.to_string(), false)
            .await
            .unwrap();
        let mut ledger = Handoffs::default();
        for idx in [2, 3] {
            db.execute("INSERT INTO gen_metadata VALUES (?1,?2)", (idx, &row[..]))
                .unwrap();
        }
        let (cursor, sample) = start.read().await.unwrap();
        ledger.record(cursor.clone(), sample);
        let first = ledger.handoff(&Value::Null, Some(110));
        assert_eq!(first["total_tokens"], 66);
        assert_eq!(first["input_tokens_details"]["cached_tokens"], 26);
        let (cursor, sample) = cursor.read().await.unwrap();
        ledger.record(cursor, sample);
        assert_eq!(
            ledger.handoff(&Value::Null, None),
            json!({"acp":{"tool_handoff":true}})
        );
        let terminal = ledger
            .settle(Some(json!({
                "input_tokens":60,"output_tokens":30,"total_tokens":90,"acp":{"generation_ms":150}
            })))
            .unwrap();
        assert_eq!(terminal["total_tokens"], 24);
        assert_eq!(terminal["acp"]["generation_ms"], 40);
    }

    #[tokio::test]
    async fn only_a_new_session_can_measure_its_lazily_created_database() {
        let root = tempfile::tempdir().unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        assert!(Cursor::start(root.path(), &id, false).await.is_none());
        let cursor = Cursor::start(root.path(), &id, true).await.unwrap();
        std::fs::create_dir_all(cursor.path.parent().unwrap()).unwrap();
        let db = Connection::open(&cursor.path).unwrap();
        db.execute_batch(
            "CREATE TABLE gen_metadata(idx INTEGER PRIMARY KEY,data BLOB);
            INSERT INTO gen_metadata VALUES(0, X'0A0C220A1007180A2003280D4804');",
        )
        .unwrap();
        let (cursor, counts) = cursor.read().await.unwrap();
        assert_eq!(counts["total_tokens"], 33);
        let mut ledger = Handoffs::default();
        let keyed = json!({"input_tokens":10,"output_tokens":2,"total_tokens":12});
        assert_eq!(ledger.handoff(&keyed, None)["total_tokens"], 12);
        ledger.record(cursor, counts);
        assert_eq!(ledger.handoff(&keyed, None)["acp"]["tool_handoff"], true);
        let corrected = ledger
            .settle(Some(json!({
                "input_tokens":9,"output_tokens":5,"total_tokens":14,
                "acp":{"context_used":100}
            })))
            .unwrap();
        assert_eq!(
            corrected,
            json!({"total_tokens":2,"acp":{"context_used":100}})
        );
    }

    #[test]
    fn cancel_after_two_handoffs_keeps_both_measurements_without_counting_them_twice() {
        let mut ledger = Handoffs::default();
        let mut usage = TurnUsage::default();
        for (id, tokens) in [("first", 8), ("second", 13)] {
            usage.observe(&json!({"messageId":id,"usage":{"input_tokens":tokens,"output_tokens":2}}));
            let recorded = ledger.handoff(&usage.keyed, None);
            assert_eq!(recorded["total_tokens"], tokens + 2);
        }
        let remainder = ledger.settle(usage.interrupted(None, &Value::Null)).unwrap();
        assert_eq!(remainder["input_tokens"], 0);
        assert_eq!(remainder["output_tokens"], 0);
        assert_eq!(remainder["total_tokens"], 0);
        assert_eq!(ledger.reported["total_tokens"], 25);
        assert!(ledger.settle(usage.interrupted(None, &Value::Null)).is_none());
    }

    #[test]
    fn keyed_snapshots_are_deltas_and_interruptions_keep_only_the_unbooked_part() {
        let mut ledger = Handoffs::default();
        let mut usage = TurnUsage::default();
        for (id, n, expected) in [("a", 10, 12), ("a", 10, 0), ("a", 13, 3), ("b", 5, 7)] {
            usage.observe(&json!({"messageId":id,"usage":{"input_tokens":n,"output_tokens":2}}));
            let step = ledger.handoff(&usage.keyed, None);
            assert_eq!(step["total_tokens"].as_u64().unwrap_or_default(), expected);
        }
        usage.observe(
            &json!({"used":9876,"messageId":"c","usage":{"input_tokens":8,"output_tokens":1}}),
        );
        let cancelled = ledger
            .settle(usage.interrupted(None, &Value::Null))
            .unwrap();
        assert_eq!(cancelled["total_tokens"], 9);
        assert_eq!(cancelled["input_tokens"], 8);
        assert!(ledger
            .settle(usage.interrupted(None, &Value::Null))
            .is_none());
    }
}
