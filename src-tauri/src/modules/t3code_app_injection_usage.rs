//! Read T3 Code's existing thread projections without migrating or writing its database.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::DateTime;
use rusqlite::types::ValueRef;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::modules::antigravity_token_usage::protobuf::{
    parse_gen_metadata_proto, parse_step_metadata_slim, ParsedGenMetadataProto,
};
use crate::modules::sqlite_file_stamp::{SqliteFileStamp, SQLITE_METADATA_RECHECK};
use crate::modules::{logger, t3code_provider_bindings::antigravity_profile_dir};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Conversation {
    pub environment_id: String,
    pub thread_id: String,
    pub provider_instance_id: String,
    pub driver: String,
    pub context_provider_thread_id: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ContextUsage {
    used_tokens: u64,
    max_tokens: u64,
}

impl ContextUsage {
    fn from_payload(raw: Option<&str>) -> Option<Self> {
        let usage: serde_json::Value = serde_json::from_str(raw?).ok()?;
        let used_tokens = usage.get("usedTokens")?.as_u64()?;
        let max_tokens = usage.get("maxTokens")?.as_u64().filter(|max| *max > 0)?;
        Some(Self {
            used_tokens,
            max_tokens,
        })
    }
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ThreadUsage {
    pub native_thread_id: Option<String>,
    pub activity_revision: Option<String>,
    pub total_input_tokens: Option<i64>,
    pub total_cached_tokens: Option<i64>,
    pub context: Option<ContextUsage>,
    antigravity_speed: Option<AntigravitySpeed>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AntigravitySpeed {
    rate: f64,
    overall_rate: Option<f64>,
    streaming_rate: Option<f64>,
    output_tokens: u64,
    elapsed_seconds: f64,
    first_response_ms: Option<f64>,
}

impl AntigravitySpeed {
    fn from_metadata(metadata: &ParsedGenMetadataProto) -> Option<Self> {
        let usage = metadata.usage.as_ref()?;
        let output_tokens = usage.output_tokens;
        let first_response = metadata.time_to_first_token;
        let streaming = metadata.streaming_duration?;
        if streaming < Duration::from_millis(50) {
            return None;
        }
        let elapsed = match first_response {
            Some(first_response) => first_response.checked_add(streaming)?,
            None => streaming,
        };
        let elapsed_seconds = elapsed.as_secs_f64();
        let combined_output = usage.raw_combined_output.or_else(|| {
            if usage.thinking_tokens == 0 {
                (output_tokens > 0).then_some(output_tokens)
            } else {
                output_tokens.checked_add(usage.thinking_tokens)
            }
        });
        let effective_output = if output_tokens > 0 {
            output_tokens
        } else {
            combined_output.filter(|&tokens| tokens > 0)?
        };
        Some(Self {
            rate: effective_output as f64 / elapsed_seconds,
            overall_rate: combined_output.map(|tokens| tokens as f64 / elapsed_seconds),
            streaming_rate: combined_output.map(|tokens| tokens as f64 / streaming.as_secs_f64()),
            output_tokens: effective_output,
            elapsed_seconds,
            first_response_ms: first_response.map(|duration| duration.as_secs_f64() * 1000.0),
        })
    }
}

#[derive(Clone)]
pub(super) struct ThreadUsageStamp {
    projection: SqliteFileStamp,
    native: Option<(PathBuf, SqliteFileStamp)>,
    checked_at: Instant,
}

impl ThreadUsageStamp {
    fn is_current(&self, projection: Option<&SqliteFileStamp>, now: Instant) -> bool {
        now.duration_since(self.checked_at) < SQLITE_METADATA_RECHECK
            && projection == Some(&self.projection)
            && self.native.as_ref().is_none_or(|(path, stamp)| {
                SqliteFileStamp::read(path).ok().as_ref() == Some(stamp)
            })
    }
}

pub(super) fn read_thread_usage(
    state_dir: &Path,
    conversation: &Conversation,
    model: Option<&str>,
    cached: Option<(ThreadUsage, ThreadUsageStamp)>,
) -> rusqlite::Result<(ThreadUsage, Option<ThreadUsageStamp>)> {
    let path = state_dir.join("statev2.sqlite");
    let checked_at = Instant::now();
    let projection = SqliteFileStamp::read(&path).ok();
    if let Some((usage, stamp)) = cached {
        if stamp.is_current(projection.as_ref(), checked_at) {
            return Ok((usage, Some(stamp)));
        }
    }
    let mut stamp = projection.map(|projection| ThreadUsageStamp {
        projection,
        native: None,
        checked_at,
    });
    if !path.is_file() {
        return Ok((ThreadUsage::default(), stamp));
    }
    let conn = open_read_only(&path)?;
    let mut usage = read_projection(&conn, conversation)?;
    if let ("antigravity", Some(provider_thread), Some(native_session), Some(model)) = (
        conversation.driver.as_str(),
        conversation.context_provider_thread_id.as_deref(),
        usage.native_thread_id.as_deref(),
        model,
    ) {
        let Some(path) = antigravity_speed_db_path(state_dir, conversation, native_session) else {
            return Ok((usage, stamp));
        };
        stamp = stamp.and_then(|mut stamp| {
            stamp.native = Some((path.clone(), SqliteFileStamp::read(&path).ok()?));
            Some(stamp)
        });
        match read_antigravity_speed(&conn, &path, conversation, provider_thread, model) {
            Ok(speed) => usage.antigravity_speed = speed,
            Err(error) => {
                stamp = None;
                logger::log_warn(&format!(
                    "[T3 Code Usage] Antigravity speed unavailable: {error}"
                ));
            }
        }
    }
    Ok((usage, stamp))
}

fn open_read_only(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(Duration::from_millis(50))?;
    Ok(conn)
}

#[cfg(test)]
mod poll_tests {
    use super::*;

    #[test]
    fn t3_usage_reuses_unchanged_projection_but_reads_new_context_from_wal() {
        let state = tempfile::tempdir().unwrap();
        let db = Connection::open(state.path().join("statev2.sqlite")).unwrap();
        db.execute_batch(
            r#"PRAGMA journal_mode=WAL;
               CREATE TABLE orchestration_v2_projection_provider_threads(
                   thread_id, provider_instance_id, driver, owner_node_id, provider_thread_id,
                   updated_at, payload_json
               );
               INSERT INTO orchestration_v2_projection_provider_threads VALUES
                   ('thread', 'provider', 'codex', NULL, 'native', 1,
                    '{"contextUsage":{"usedTokens":100,"maxTokens":1000}}');"#,
        )
        .unwrap();
        let conversation = Conversation {
            environment_id: "local".into(),
            thread_id: "thread".into(),
            provider_instance_id: "provider".into(),
            driver: "codex".into(),
            context_provider_thread_id: Some("native".into()),
        };
        let (usage, stamp) = read_thread_usage(state.path(), &conversation, None, None).unwrap();
        let stamp = stamp.unwrap();
        assert_eq!(usage.context.as_ref().unwrap().used_tokens, 100);
        let checked_at = stamp.checked_at;
        let (usage, stamp) = read_thread_usage(
            state.path(), &conversation, None, Some((usage, stamp)),
        )
        .unwrap();
        assert_eq!(stamp.as_ref().unwrap().checked_at, checked_at);

        db.execute(
            "UPDATE orchestration_v2_projection_provider_threads
             SET payload_json=json_set(payload_json, '$.contextUsage.usedTokens', 500)",
            [],
        )
        .unwrap();
        let (usage, _) = read_thread_usage(
            state.path(), &conversation, None, Some((usage, stamp.unwrap())),
        )
        .unwrap();
        assert_eq!(usage.context.unwrap().used_tokens, 500);
    }

    #[test]
    fn t3_usage_rechecks_when_an_independent_native_db_appears() {
        let state = tempfile::tempdir().unwrap();
        let projection = state.path().join("statev2.sqlite");
        let native = state.path().join("native.db");
        let stamp = ThreadUsageStamp {
            projection: SqliteFileStamp::read(&projection).unwrap(),
            native: Some((native.clone(), SqliteFileStamp::read(&native).unwrap())),
            checked_at: Instant::now(),
        };
        let unchanged = SqliteFileStamp::read(&projection).unwrap();
        assert!(stamp.is_current(Some(&unchanged), Instant::now()));
        Connection::open(native)
            .unwrap()
            .execute_batch("CREATE TABLE gen_metadata(idx, data)")
            .unwrap();
        assert!(!stamp.is_current(Some(&unchanged), Instant::now()));
    }
}

fn read_projection(
    conn: &Connection,
    conversation: &Conversation,
) -> rusqlite::Result<ThreadUsage> {
    let current = conn
        .query_row(
            "SELECT provider_thread_id,
                CASE WHEN json_valid(payload_json)
                     AND json_extract(payload_json, '$.nativeThreadRef.driver') = ?3
                     AND json_extract(payload_json, '$.nativeThreadRef.strength') = 'strong'
                     THEN json_extract(payload_json, '$.nativeThreadRef.nativeId') END,
                CASE WHEN json_valid(payload_json)
                     THEN json_extract(payload_json, '$.contextUsage') END
         FROM orchestration_v2_projection_provider_threads
         WHERE thread_id=?1 AND provider_instance_id=?2 AND driver=?3
           AND owner_node_id IS NULL
         ORDER BY (provider_thread_id = ?4) DESC, updated_at DESC, provider_thread_id DESC LIMIT 1",
            params![
                conversation.thread_id,
                conversation.provider_instance_id,
                conversation.driver,
                conversation.context_provider_thread_id,
            ],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .optional()?;
    let Some((provider_thread_id, native_id, context)) = current else {
        return Ok(ThreadUsage::default());
    };
    // Older projections can still provide context and native IDs without activity metadata.
    let activity_revision = conn
        .query_row(
            "SELECT ordinal, completed_at, run_attempt_id FROM (
                 SELECT ordinal, completed_at, run_attempt_id, status
                 FROM orchestration_v2_projection_provider_turns
                 WHERE provider_thread_id=?1 AND thread_id=?2
                 ORDER BY ordinal DESC LIMIT 64
             )
             WHERE status='completed' AND completed_at IS NOT NULL
             ORDER BY ordinal DESC LIMIT 1",
            params![provider_thread_id, conversation.thread_id],
            |row| {
                let ordinal: i64 = row.get(0)?;
                let completed_at: String = row.get(1)?;
                let attempt: Option<String> = row.get(2)?;
                Ok(format!(
                    "{provider_thread_id}:{ordinal}:{completed_at}:{}",
                    attempt.unwrap_or_default()
                ))
            },
        )
        .optional()
        .unwrap_or_default();
    let mut usage = ThreadUsage {
        activity_revision,
        ..ThreadUsage::default()
    };
    if conversation.context_provider_thread_id.as_deref() == Some(provider_thread_id.as_str()) {
        usage.context = ContextUsage::from_payload(context.as_deref());
        if usage.context.is_none() {
            let context: Option<String> = conn
                .query_row(
                    "SELECT json_extract(payload_json, '$.tokenUsage')
                     FROM (
                       SELECT payload_json
                       FROM orchestration_v2_projection_provider_turns
                       WHERE provider_thread_id=?1 AND thread_id=?2 ORDER BY ordinal DESC LIMIT 64
                     )
                     WHERE CASE WHEN json_valid(payload_json)
                          THEN json_type(payload_json, '$.tokenUsage')='object' END
                     LIMIT 1",
                    params![provider_thread_id, conversation.thread_id],
                    |row| row.get(0),
                )
                .optional()?;
            usage.context = ContextUsage::from_payload(context.as_deref());
        }
    }
    if conversation.driver == "codex" {
        // The T3 chat UUID is distinct from the Codex UUID in gateway requests.
        usage.native_thread_id = native_id
            .as_deref()
            .and_then(|id| uuid::Uuid::parse_str(&id).ok())
            .map(|id| id.hyphenated().to_string());
    }
    if conversation.driver != "antigravity" {
        return Ok(usage);
    }
    if conversation.context_provider_thread_id.as_deref() == Some(provider_thread_id.as_str()) {
        usage.native_thread_id = native_id;
    }

    // The upstream per-turn counters include cache reads in inputTokens.
    // A turn can span several model calls. Use its time window only to scope the native sample.
    let mut statement = conn.prepare(
        "SELECT CASE WHEN json_valid(payload_json)
                    AND json_extract(payload_json, '$.turnTokenUsage.usageStatus')='complete'
                    THEN json_extract(payload_json, '$.turnTokenUsage.inputTokens') END,
                CASE WHEN json_valid(payload_json)
                    AND json_extract(payload_json, '$.turnTokenUsage.usageStatus')='complete'
                    THEN json_extract(payload_json, '$.turnTokenUsage.cachedInputTokens') END
         FROM (
           SELECT payload_json, thread_id, status
           FROM orchestration_v2_projection_provider_turns
           WHERE provider_thread_id=?1 ORDER BY ordinal DESC LIMIT 64
         )
         WHERE thread_id=?2 AND status='completed'",
    )?;
    let mut rows = statement.query(params![provider_thread_id, conversation.thread_id])?;
    let mut input = 0_i64;
    let mut cached = 0_i64;
    while let Some(row) = rows.next()? {
        let (Ok(Some(total)), Ok(Some(hit))) =
            (row.get::<_, Option<i64>>(0), row.get::<_, Option<i64>>(1))
        else {
            continue;
        };
        if total <= 0 || !(0..=total).contains(&hit) {
            continue;
        }
        let Some(next_input) = input
            .checked_add(total)
            .filter(|value| *value <= 9_007_199_254_740_991)
        else {
            break;
        };
        input = next_input;
        cached += hit;
    }
    if input > 0 {
        usage.total_input_tokens = Some(input);
        usage.total_cached_tokens = Some(cached);
    }
    Ok(usage)
}

fn antigravity_speed_db_path(
    state_dir: &Path,
    conversation: &Conversation,
    native_session: &str,
) -> Option<PathBuf> {
    if native_session.is_empty()
        || !native_session
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return None;
    }
    Some(
        antigravity_profile_dir(state_dir, &conversation.provider_instance_id)
            .join("antigravity-acp")
            .join("conversations")
            .join(format!("{native_session}.db")),
    )
}

fn read_antigravity_speed(
    projection: &Connection,
    path: &Path,
    conversation: &Conversation,
    provider_thread: &str,
    model: &str,
) -> rusqlite::Result<Option<AntigravitySpeed>> {
    // Match the model recorded by T3 for this run. Native response model names can differ
    // from the picker slug, even for a single model (for example, gemini-4-argon-trial).
    let window: Option<(String, String)> = projection.query_row(
        "SELECT turn.started_at, turn.completed_at
         FROM (
           SELECT started_at, completed_at, run_attempt_id, status
           FROM orchestration_v2_projection_provider_turns
           WHERE provider_thread_id=?1 AND thread_id=?2 ORDER BY ordinal DESC LIMIT 1
         ) AS turn
         JOIN orchestration_v2_projection_run_attempts AS attempt ON attempt.attempt_id=turn.run_attempt_id
         JOIN orchestration_v2_projection_runs AS run ON run.run_id=attempt.run_id
         WHERE turn.status='completed' AND turn.completed_at IS NOT NULL
           AND CASE WHEN json_valid(run.payload_json) THEN json_extract(run.payload_json, '$.modelSelection.model') END = ?3",
        params![provider_thread, conversation.thread_id, model],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?;
    let Some((start, end)) = window else {
        return Ok(None);
    };
    let (Ok(start), Ok(end)) = (
        DateTime::parse_from_rfc3339(&start),
        DateTime::parse_from_rfc3339(&end),
    ) else {
        return Ok(None);
    };
    let turn_window = start.timestamp_millis()..=end.timestamp_millis();
    if !path.is_file() {
        return Ok(None);
    }

    let native = open_read_only(path)?;
    let mut samples = native.prepare(
        "SELECT CASE WHEN length(data)<=?1 THEN data END FROM gen_metadata ORDER BY idx DESC LIMIT 8",
    )?;
    // Only associate a generator record with a completed native PLANNER_RESPONSE (15 / 3).
    let mut reply_step =
        native.prepare("SELECT metadata FROM steps WHERE idx=?1 AND step_type=15 AND status=3")?;
    let mut rows = samples.query([4 * 1024 * 1024])?;
    while let Some(row) = rows.next()? {
        let ValueRef::Blob(data) = row.get_ref(0)? else {
            continue;
        };
        let sample = parse_gen_metadata_proto(data);
        for index in &sample.step_indices {
            let started_at = reply_step
                .query_row([index], |row| {
                    Ok(match row.get_ref(0)? {
                        ValueRef::Blob(data) => parse_step_metadata_slim(data).timestamp_ms,
                        _ => None,
                    })
                })
                .optional()?
                .flatten();
            if started_at.is_some_and(|timestamp| turn_window.contains(&timestamp)) {
                return Ok(AntigravitySpeed::from_metadata(&sample));
            }
        }
    }
    Ok(None)
}
