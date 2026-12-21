use super::jsonl::JsonlReader;
use sha2::{Digest, Sha256};
use std::io::{self, BufReader, Seek, SeekFrom};

const JSONL_CHECKPOINT_BYTES: usize = 4 * 1024 * 1024;
const JSONL_CHECKPOINT_STEPS: usize = 8192;
const JSONL_DIGEST_BUFFER: usize = 64 * 1024;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct JsonlAnchor {
    volume: u64,
    index: u64,
    offset: u64,
    size: u64,
    digest: [u8; 32],
}

#[derive(Serialize, Deserialize)]
struct JsonlCheckpoint<T> {
    anchor: JsonlAnchor,
    state: T,
    skipped_records: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum JsonlKind {
    Rpc,
    Transcript,
}

struct JsonlScan {
    usage: ParsedTranscriptTelemetry,
    size_mtime: (u64, u64),
    checkpoint: Option<Vec<u8>>,
    skipped_records: bool,
}

fn jsonl_file_id(file: &File) -> io::Result<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let metadata = file.metadata()?;
        return Ok((metadata.dev(), metadata.ino()));
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::{
            Foundation::HANDLE,
            Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION},
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle() as _), &mut info) }
            .map_err(io::Error::other)?;
        return Ok((
            info.dwVolumeSerialNumber.into(),
            (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        ));
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = file;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "JSONL file identity unavailable",
        ))
    }
}

// Neither native writer is owned by the scanner. A matching file identity
// alone cannot rule out an in-place edit followed by an append.
fn hash_jsonl_prefix(file: &mut File, from: u64, to: u64, prefix: &mut Sha256) -> io::Result<()> {
    file.seek(SeekFrom::Start(from))?;
    let mut remaining = to - from;
    let mut buffer = [0; JSONL_DIGEST_BUFFER];
    while remaining > 0 {
        let len = remaining.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..len])?;
        prefix.update(&buffer[..len]);
        remaining -= len as u64;
    }
    Ok(())
}

#[derive(Default)]
struct JsonlReadProgress {
    offset: u64,
    skipped_records: bool,
}

type JsonlVerifiedPrefix = (u64, Sha256);

fn cached_jsonl_prefix<T: serde::de::DeserializeOwned>(
    file: &mut File,
    len: u64,
    payload: Option<&[u8]>,
) -> Option<(T, JsonlReadProgress, JsonlVerifiedPrefix)> {
    let payload = payload.filter(|bytes| bytes.len() <= JSONL_CHECKPOINT_BYTES)?;
    let checkpoint: JsonlCheckpoint<T> = serde_json::from_slice(payload).ok()?;
    let anchor = checkpoint.anchor;
    if anchor.offset == 0
        || anchor.offset > anchor.size
        || anchor.size >= len
        || jsonl_file_id(file).ok()? != (anchor.volume, anchor.index)
    {
        return None;
    }
    let mut hash = Sha256::new();
    hash_jsonl_prefix(file, 0, anchor.offset, &mut hash).ok()?;
    if <[u8; 32]>::from(hash.clone().finalize()) != anchor.digest {
        return None;
    }
    Some((
        checkpoint.state,
        JsonlReadProgress {
            offset: anchor.offset,
            skipped_records: checkpoint.skipped_records,
        },
        (anchor.offset, hash),
    ))
}

fn encode_jsonl_prefix<T: Serialize>(
    file: &mut File,
    len: u64,
    progress: &JsonlReadProgress,
    state: &T,
    (from, mut hash): JsonlVerifiedPrefix,
) -> Option<Vec<u8>> {
    if progress.offset == 0 {
        return None;
    }
    let (volume, index) = jsonl_file_id(file).ok()?;
    hash_jsonl_prefix(file, from, progress.offset, &mut hash).ok()?;
    let anchor = JsonlAnchor {
        volume,
        index,
        offset: progress.offset,
        size: len,
        digest: hash.finalize().into(),
    };
    bounded_json(
        &JsonlCheckpoint {
            anchor,
            state,
            skipped_records: progress.skipped_records,
        },
        JSONL_CHECKPOINT_BYTES,
    )
    .ok()
}

fn scan_jsonl(
    path: &Path,
    kind: JsonlKind,
    checkpoint: Option<&[u8]>,
    keep_checkpoint: bool,
) -> io::Result<JsonlScan> {
    let mut file = File::open(path)?;
    let before = file.metadata()?;
    let len = before.len();
    let mut checkpoint_out = None;

    let (usage, progress) = match kind {
        JsonlKind::Rpc => {
            let (mut state, mut progress, prefix): (RpcUsage, _, _) =
                cached_jsonl_prefix(&mut file, len, checkpoint).unwrap_or_default();
            file.seek(SeekFrom::Start(progress.offset))?;
            let remaining = (&mut file).take(len - progress.offset);
            let tail = state.read(
                &mut JsonlReader::new(BufReader::new(remaining)),
                &mut progress,
            )?;
            if keep_checkpoint && state.turns.len() <= JSONL_CHECKPOINT_STEPS {
                checkpoint_out = encode_jsonl_prefix(&mut file, len, &progress, &state, prefix);
            }
            if let Some(turn) = tail {
                state.turns.insert(turn.step_index, turn);
            }
            let turns = sort_turns(state.turns);
            let created_at_ms = turns
                .iter()
                .find_map(|turn| turn.timestamp.as_deref().and_then(parse_timestamp_ms));
            let step_count = turns
                .last()
                .map_or(0, |turn| turn.step_index.saturating_add(1))
                .max(turns.len());
            (
                ParsedTranscriptTelemetry {
                    step_count,
                    created_at_ms,
                    turns,
                },
                progress,
            )
        }
        JsonlKind::Transcript => {
            let (mut state, mut progress, prefix): (TranscriptUsage, _, _) =
                cached_jsonl_prefix(&mut file, len, checkpoint).unwrap_or_default();
            file.seek(SeekFrom::Start(progress.offset))?;
            let remaining = (&mut file).take(len - progress.offset);
            let tail = state.read(
                &mut JsonlReader::new(BufReader::new(remaining)),
                &mut progress,
            )?;
            if keep_checkpoint && state.by_step.len() <= JSONL_CHECKPOINT_STEPS {
                checkpoint_out = encode_jsonl_prefix(&mut file, len, &progress, &state, prefix);
            }
            (state.finish(tail), progress)
        }
    };

    let after = file.metadata()?;
    if len != after.len() || before.modified()? != after.modified()? {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "JSONL changed during scan",
        ));
    }
    Ok(JsonlScan {
        usage,
        size_mtime: metadata_to_size_mtime(&before),
        checkpoint: checkpoint_out,
        skipped_records: progress.skipped_records,
    })
}

#[cfg(test)]
pub fn parse_rpc_usage_jsonl_content(content: &str) -> Vec<CachedRawTurn> {
    parse_rpc_usage_jsonl(content.as_bytes()).unwrap()
}

#[cfg(test)]
fn parse_rpc_usage_jsonl(reader: impl std::io::BufRead) -> std::io::Result<Vec<CachedRawTurn>> {
    let mut state = RpcUsage::default();
    let tail = state.read(
        &mut JsonlReader::new(reader),
        &mut JsonlReadProgress::default(),
    )?;
    if let Some(turn) = tail {
        state.turns.insert(turn.step_index, turn);
    }
    Ok(sort_turns(state.turns))
}

fn read_rpc_usage_jsonl(path: &Path) -> io::Result<Vec<CachedRawTurn>> {
    let scan = scan_jsonl(path, JsonlKind::Rpc, None, false)?;
    log_skipped_jsonl(path, scan.skipped_records);
    Ok(scan.usage.turns)
}

fn log_skipped_jsonl(path: &Path, skipped: bool) {
    if skipped {
        crate::modules::logger::log_warn(&format!(
            "[Antigravity Token Usage] Skipped oversized or invalid UTF-8 record in {}",
            path.display()
        ));
    }
}

#[derive(Default, Serialize, Deserialize)]
struct RpcUsage {
    turns: HashMap<usize, CachedRawTurn>,
    fallback_seq: usize,
}

impl RpcUsage {
    fn read(
        &mut self,
        reader: &mut JsonlReader<impl std::io::BufRead>,
        progress: &mut JsonlReadProgress,
    ) -> io::Result<Option<CachedRawTurn>> {
        while let Some(line) = reader.next_line()? {
            let Some(text) = line.text else {
                progress.skipped_records = true;
                if line.terminated {
                    progress.offset += line.bytes;
                }
                continue;
            };
            if !line.terminated {
                // Display a complete JSON value lacking its final newline, but
                // leave it outside of the committed prefix in case it grows.
                let mut next_seq = self.fallback_seq;
                return Ok(parse_rpc_usage_record(text.trim(), &mut next_seq));
            }
            progress.offset += line.bytes;
            if let Some(turn) = parse_rpc_usage_record(text.trim(), &mut self.fallback_seq) {
                self.turns.insert(turn.step_index, turn);
            }
        }
        Ok(None)
    }
}

fn sort_turns(by_step: HashMap<usize, CachedRawTurn>) -> Vec<CachedRawTurn> {
    let mut turns: Vec<_> = by_step.into_values().collect();
    turns.sort_by_key(|turn| turn.step_index);
    turns
}

fn parse_rpc_usage_record(line: &str, fallback_seq: &mut usize) -> Option<CachedRawTurn> {
    if line.is_empty() {
        return None;
    }
    let Ok(obj) = serde_json::from_str::<serde_json::Value>(line) else {
        return None;
    };
    if let Some(rec_type) = obj.get("recordType").and_then(|v| v.as_str()) {
        if rec_type != "usage" {
            return None;
        }
    }

    let raw_obj = obj.get("raw");
    let chat_model = raw_obj.and_then(|r| r.get("chatModel"));
    let raw_usage = chat_model.and_then(|cm| cm.get("usage"));
    let custom_meta = chat_model.and_then(|cm| cm.get("customMetadata"));

    let step_index = raw_obj
        .and_then(|r| r.get("stepIndices"))
        .and_then(|arr| arr.as_array())
        .and_then(|arr| arr.first())
        .and_then(json_u64)
        .or_else(|| obj.get("stepIndex").and_then(json_u64))
        .or_else(|| obj.get("sequence").and_then(json_u64))
        .map(|n| n as usize)
        .unwrap_or(*fallback_seq);
    *fallback_seq = fallback_seq.saturating_add(1);

    let thinking_tokens = obj
        .get("reasoningTokens")
        .and_then(json_u64)
        .or_else(|| obj.get("thinkingTokens").and_then(json_u64))
        .or_else(|| {
            raw_usage
                .and_then(|u| u.get("thinkingOutputTokens"))
                .and_then(json_u64)
        })
        .unwrap_or(0);

    let input_tokens = obj
        .get("inputTokens")
        .and_then(json_u64)
        .or_else(|| {
            raw_usage
                .and_then(|u| u.get("inputTokens"))
                .and_then(json_u64)
        })
        .unwrap_or(0);

    let cache_read_tokens = obj
        .get("cacheReadTokens")
        .and_then(json_u64)
        .or_else(|| {
            raw_usage
                .and_then(|u| u.get("cacheReadTokens"))
                .and_then(json_u64)
        })
        .unwrap_or(0);

    let cache_write_tokens = obj
        .get("cacheWriteTokens")
        .and_then(json_u64)
        .or_else(|| {
            raw_usage
                .and_then(|u| u.get("cacheWriteTokens"))
                .and_then(json_u64)
        })
        .unwrap_or(0);

    let output_tokens = obj
        .get("outputTokens")
        .and_then(json_u64)
        .or_else(|| {
            raw_usage
                .and_then(|u| u.get("responseOutputTokens"))
                .and_then(json_u64)
        })
        .unwrap_or_else(|| {
            let raw_combined = raw_usage
                .and_then(|u| u.get("outputTokens"))
                .and_then(json_u64)
                .unwrap_or(0);
            raw_combined.saturating_sub(thinking_tokens)
        });

    let total_tokens = input_tokens
        .saturating_add(output_tokens)
        .saturating_add(thinking_tokens)
        .saturating_add(cache_read_tokens)
        .saturating_add(cache_write_tokens);

    let friendly_model = obj
        .get("model")
        .and_then(json_nonempty_str)
        .map(ToString::to_string);

    let raw_model_enum = chat_model
        .and_then(|cm| cm.get("model"))
        .and_then(json_nonempty_str)
        .or_else(|| {
            raw_usage
                .and_then(|u| u.get("model"))
                .and_then(json_nonempty_str)
        })
        .or_else(|| {
            custom_meta
                .and_then(|m| m.get("model_enum"))
                .and_then(json_nonempty_str)
        })
        .map(ToString::to_string);

    let response_model = chat_model
        .and_then(|cm| cm.get("responseModel"))
        .and_then(json_nonempty_str)
        .map(ToString::to_string);

    let raw_api_provider = raw_usage
        .and_then(|u| u.get("apiProvider"))
        .and_then(json_nonempty_str)
        .or_else(|| obj.get("apiProvider").and_then(json_nonempty_str))
        .map(ToString::to_string);

    let message_id = raw_usage
        .and_then(|u| u.get("messageId"))
        .and_then(json_nonempty_str)
        .or_else(|| obj.get("messageId").and_then(json_nonempty_str))
        .map(ToString::to_string);

    let timestamp = obj
        .get("timestamp")
        .or_else(|| obj.get("createdAt"))
        .and_then(json_nonempty_str)
        .and_then(normalize_timestamp);

    Some(CachedRawTurn {
        step_index,
        timestamp,
        friendly_model,
        raw_model_enum,
        response_model,
        raw_api_provider,
        is_exact: true,
        source: DataSourceKind::RpcCache,
        status: 0,
        exact: ExactTokenTotals {
            input_tokens,
            output_tokens,
            thinking_tokens,
            cache_read_tokens,
            cache_write_tokens,
            total_tokens,
        },
        estimated: TurnEstimatedTotals::default(),
        message_id,
    })
}

struct ParsedTranscriptTelemetry {
    step_count: usize,
    created_at_ms: Option<i64>,
    turns: Vec<CachedRawTurn>,
}

#[derive(Default, Serialize, Deserialize)]
struct TranscriptUsage {
    by_step: HashMap<usize, CachedRawTurn>,
    max_step_seen: Option<usize>,
    valid_lines: usize,
    created_at_ms: Option<i64>,
}

impl TranscriptUsage {
    fn accept(&mut self, line: &str, last_line: bool) {
        let is_first_or_last = self.created_at_ms.is_none() || last_line;
        let is_planner = line.contains("\"PLANNER_RESPONSE\"");

        if !is_first_or_last && !is_planner {
            if line.starts_with('{') && line.ends_with('}') {
                self.valid_lines += 1;
            }
            return;
        }

        let Ok(obj) = serde_json::from_str::<serde_json::Value>(line) else {
            return;
        };
        self.valid_lines += 1;

        let step_idx = obj
            .get("step_index")
            .and_then(json_u64)
            .map(|n| n as usize)
            .unwrap_or_else(|| self.valid_lines.saturating_sub(1));

        self.max_step_seen = Some(self.max_step_seen.map_or(step_idx, |m| m.max(step_idx)));

        let ts_ms = obj
            .get("created_at")
            .and_then(json_nonempty_str)
            .and_then(parse_timestamp_ms);

        if (step_idx == 0 || self.created_at_ms.is_none()) && ts_ms.is_some() {
            self.created_at_ms = ts_ms;
        }

        if obj.get("type").and_then(|v| v.as_str()) != Some("PLANNER_RESPONSE") {
            return;
        }

        let ts = ts_ms.and_then(format_utc_ms);
        let has_exact_input = obj.get("input_tokens").is_some_and(|v| !v.is_null());
        let has_exact_output = obj.get("output_tokens").is_some_and(|v| !v.is_null());

        let friendly_model = obj
            .get("model")
            .and_then(json_nonempty_str)
            .map(ToString::to_string);

        if has_exact_input || has_exact_output {
            let input_tokens = obj.get("input_tokens").and_then(json_u64).unwrap_or(0);
            let thinking_tokens = obj.get("thinking_tokens").and_then(json_u64).unwrap_or(0);
            let raw_out = obj.get("output_tokens").and_then(json_u64).unwrap_or(0);
            let output_tokens = obj
                .get("response_output_tokens")
                .and_then(json_u64)
                .unwrap_or_else(|| {
                    if thinking_tokens > 0 && raw_out >= thinking_tokens {
                        raw_out - thinking_tokens
                    } else {
                        raw_out
                    }
                });
            let cache_read_tokens = obj.get("cache_read_tokens").and_then(json_u64).unwrap_or(0);
            let cache_write_tokens = obj
                .get("cache_write_tokens")
                .and_then(json_u64)
                .unwrap_or(0);
            let total_tokens = input_tokens
                .saturating_add(output_tokens)
                .saturating_add(thinking_tokens)
                .saturating_add(cache_read_tokens)
                .saturating_add(cache_write_tokens);

            self.by_step.insert(
                step_idx,
                CachedRawTurn {
                    step_index: step_idx,
                    timestamp: ts,
                    friendly_model,
                    raw_model_enum: None,
                    response_model: None,
                    raw_api_provider: None,
                    is_exact: true,
                    source: DataSourceKind::TranscriptJsonl,
                    status: 0,
                    exact: ExactTokenTotals {
                        input_tokens,
                        output_tokens,
                        thinking_tokens,
                        cache_read_tokens,
                        cache_write_tokens,
                        total_tokens,
                    },
                    estimated: TurnEstimatedTotals::default(),
                    message_id: None,
                },
            );
        } else {
            let mut readable_bytes = 0usize;
            if let Some(c) = obj.get("content").and_then(|v| v.as_str()) {
                readable_bytes = readable_bytes.saturating_add(c.len());
            }
            if let Some(th) = obj.get("thinking").and_then(|v| v.as_str()) {
                readable_bytes = readable_bytes.saturating_add(th.len());
            }
            if let Some(tc) = obj.get("tool_calls") {
                if !tc.is_null() {
                    readable_bytes = readable_bytes.saturating_add(tc.to_string().len());
                }
            }
            if readable_bytes == 0 {
                readable_bytes = line.len();
            }
            let est_out = estimate_tokens_from_bytes(readable_bytes);
            self.by_step.insert(
                step_idx,
                CachedRawTurn {
                    step_index: step_idx,
                    timestamp: ts,
                    friendly_model,
                    raw_model_enum: None,
                    response_model: None,
                    raw_api_provider: None,
                    is_exact: false,
                    source: DataSourceKind::TranscriptJsonl,
                    status: 0,
                    exact: ExactTokenTotals::default(),
                    estimated: TurnEstimatedTotals {
                        input_tokens: 0,
                        output_tokens: est_out,
                        total_tokens: est_out,
                    },
                    message_id: None,
                },
            );
        }
    }

    fn finish(mut self, tail: String) -> ParsedTranscriptTelemetry {
        if !tail.is_empty() {
            self.accept(&tail, true);
        }
        ParsedTranscriptTelemetry {
            step_count: self
                .max_step_seen
                .map_or(0, |step| step.saturating_add(1))
                .max(self.valid_lines),
            created_at_ms: self.created_at_ms,
            turns: sort_turns(self.by_step),
        }
    }
}

impl TranscriptUsage {
    fn read(
        &mut self,
        reader: &mut JsonlReader<impl std::io::BufRead>,
        progress: &mut JsonlReadProgress,
    ) -> io::Result<String> {
        let mut tail = String::new();
        let mut end = progress.offset;
        while let Some(line) = reader.next_line()? {
            let start = end;
            end += line.bytes;
            let Some(text) = line.text else {
                progress.skipped_records = true;
                if tail.is_empty() && line.terminated {
                    progress.offset = end;
                }
                continue;
            };
            let text = text.trim();
            if text.is_empty() {
                if tail.is_empty() && line.terminated {
                    progress.offset = end;
                }
                continue;
            }
            if !tail.is_empty() {
                self.accept(&tail, false);
                tail.clear();
            }
            // Only an ordinary row following the first timestamp needs
            // lookahead for its explicit step index at the end of the file.
            if line.terminated
                && (self.created_at_ms.is_none() || text.contains(r#""PLANNER_RESPONSE""#))
            {
                self.accept(text, false);
                progress.offset = end;
            } else {
                tail.push_str(text);
                progress.offset = start;
            }
        }
        Ok(tail)
    }
}

fn read_transcript_jsonl(path: &Path) -> io::Result<JsonlScan> {
    let scan = scan_jsonl(path, JsonlKind::Transcript, None, false)?;
    log_skipped_jsonl(path, scan.skipped_records);
    Ok(scan)
}

#[cfg(test)]
fn parse_transcript_jsonl_content(content: &str) -> ParsedTranscriptTelemetry {
    let mut state = TranscriptUsage::default();
    let tail = state
        .read(
            &mut JsonlReader::new(content.as_bytes()),
            &mut JsonlReadProgress::default(),
        )
        .unwrap();
    state.finish(tail)
}
