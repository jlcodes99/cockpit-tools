//! Self-contained, strictly bounded hot-cache checkpoints.
//!
//! Normal turns (`<= MAX_CHECKPOINT_BYTES`) are stored as plain JSON text for
//! zero-overhead reads; oversized repetitive turns are transparently compressed
//! into a single self-contained `zstd:<base64>` cell so no external chunk table
//! (`native_rebuild_items_v1`) or manifest archive (`native_rebuild_history_v1`)
//! is ever needed.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

const ZSTD_PREFIX: &str = "zstd:";
const PARTIAL_COMPRESS_THRESHOLD_BYTES: usize = 4 * 1024;
const PARAMETER_COMPRESS_THRESHOLD_BYTES: usize = 64 * 1024;

pub(super) struct Metadata {
    pub thread: String,
    pub account: String,
    pub parameters: Option<String>,
}

struct StoredPayload {
    transcript: String,
    parameters: Option<String>,
    bytes: usize,
}

pub(in crate::modules::codex_native_api::identity) struct Encoded {
    partial: Option<StoredPayload>,
}

pub(super) fn initialize(connection: &Connection) -> rusqlite::Result<()> {
    super::super::maintenance::ensure_created_column(connection, "native_rebuild_checkpoints_v1")?;
    connection.execute_batch(
        "CREATE INDEX IF NOT EXISTS native_rebuild_checkpoints_v1_evict
            ON native_rebuild_checkpoints_v1(created ASC, response ASC);
         CREATE INDEX IF NOT EXISTS native_rebuild_checkpoints_v1_thread
            ON native_rebuild_checkpoints_v1(caller, thread, created DESC, response DESC);",
    )
}

pub(crate) fn encode_zstd_text(raw: &str) -> Result<String, ServiceError> {
    let compressed = zstd::stream::encode_all(raw.as_bytes(), 1).map_err(storage)?;
    Ok(format!("{ZSTD_PREFIX}{}", STANDARD.encode(compressed)))
}

pub(crate) fn decode_text(raw: &str) -> Result<String, ServiceError> {
    if let Some(encoded) = raw.strip_prefix(ZSTD_PREFIX) {
        let compressed = STANDARD.decode(encoded).map_err(storage)?;
        let bytes = zstd::stream::decode_all(compressed.as_slice()).map_err(storage)?;
        String::from_utf8(bytes).map_err(storage)
    } else {
        Ok(raw.to_owned())
    }
}

pub(crate) fn decode_transcript(raw: &str) -> Result<Vec<Value>, ServiceError> {
    let decoded = decode_text(raw)?;
    serde_json::from_str(&decoded).map_err(storage)
}

pub(super) fn metadata(
    connection: &Connection,
    caller: &str,
    response: &str,
) -> Result<Option<Metadata>, ServiceError> {
    let row: Option<(String, String, Option<String>)> = connection
        .query_row(
            "SELECT thread,account,parameters
             FROM native_rebuild_checkpoints_v1
             WHERE caller=?1 AND response=?2",
            params![caller, response],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(storage)?;
    let Some((thread, account, parameters)) = row else {
        return Ok(None);
    };
    let parameters = parameters.as_deref().map(decode_text).transpose()?;
    Ok(Some(Metadata {
        thread,
        account,
        parameters,
    }))
}

pub(super) fn transcript(
    connection: &Connection,
    caller: &str,
    thread: Option<&str>,
    response: &str,
) -> Result<Option<Vec<Value>>, ServiceError> {
    let raw: Option<String> = connection
        .query_row(
            "SELECT transcript
             FROM native_rebuild_checkpoints_v1
             WHERE caller=?1 AND response=?2 AND (?3 IS NULL OR thread=?3)",
            params![caller, response, thread],
            |row| row.get(0),
        )
        .optional()
        .map_err(storage)?;
    raw.as_deref().map(decode_transcript).transpose()
}

impl Encoded {
    /// Partial observations never enter the successful checkpoint table or
    /// activate a generation. Each row is self-contained and bounded inline.
    pub fn publish_partial(
        &self,
        transaction: &Transaction<'_>,
        binding: &Binding,
        response: &str,
    ) -> Result<(), ServiceError> {
        // An entry larger than the whole cache would evict every other
        // conversation and then itself. Never insert such an entry.
        let Some(payload) = &self.partial else {
            return Ok(());
        };
        transaction
            .execute(
                "INSERT OR IGNORE INTO native_partial_history_v1
                    (caller,response,thread,session,account,owner,transcript,parameters,bytes,created)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![
                    binding.caller,
                    response,
                    binding.thread_id,
                    binding.session_id,
                    binding.account_id,
                    binding.owner_id,
                    payload.transcript,
                    payload.parameters,
                    payload.bytes as i64,
                    timestamp()
                ],
            )
            .map_err(storage)?;
        super::super::partial_history::evict_partial_cache(transaction)
    }

    /// Serialization and optional compression happen before acquiring the
    /// identity write lock/transaction.
    pub fn prepare(
        input: &[Value],
        output: &[Value],
        parameters: Option<&Value>,
    ) -> Result<Self, ServiceError> {
        let items = transcript_items(input, output);
        let limit = super::super::partial_history::MAX_PARTIAL_CACHE_BYTES as usize;
        let (params, raw_params) = if let Some(value) = parameters {
            let Some((text, raw)) = fit_partial(value, limit)? else {
                return Ok(Self { partial: None });
            };
            (Some(text), raw)
        } else {
            (None, 0)
        };
        // SQLite length(TEXT) counts characters, while the bytes column
        // tracks uncompressed UTF-8 for the continuation request limit.
        let used = params.as_ref().map_or(0, |p| p.chars().count());
        let Some((transcript, raw)) = fit_partial(&items, limit.saturating_sub(used))? else {
            return Ok(Self { partial: None });
        };
        Ok(Self {
            partial: Some(StoredPayload {
                transcript,
                parameters: params,
                bytes: raw.saturating_add(raw_params),
            }),
        })
    }
}

// Borrow inline images instead of cloning the full transcript at completion.
fn transcript_items<'a>(input: &'a [Value], output: &'a [Value]) -> Vec<&'a Value> {
    input
        .iter()
        .filter(|item| item["type"] != "compaction_trigger")
        .chain(output)
        .collect()
}

// Stop serializing as soon as even the compressed representation cannot fit.
struct LimitedBuffer {
    bytes: Vec<u8>,
    limit: usize,
    full: bool,
}

impl std::io::Write for LimitedBuffer {
    fn write(&mut self, part: &[u8]) -> std::io::Result<usize> {
        if part.len() > self.limit.saturating_sub(self.bytes.len()) {
            self.full = true;
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        self.bytes.extend_from_slice(part);
        Ok(part.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct CountRaw<W> {
    inner: W,
    bytes: usize,
}
impl<W: std::io::Write> std::io::Write for CountRaw<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(bytes)?;
        self.bytes += n;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn fit_partial<T: serde::Serialize + ?Sized>(
    value: &T,
    budget: usize,
) -> Result<Option<(String, usize)>, ServiceError> {
    if let Some((text, raw)) = fit_json(value, PARTIAL_COMPRESS_THRESHOLD_BYTES, false)? {
        return Ok((text.chars().count() <= budget).then_some((text, raw)));
    }
    fit_json(value, budget, true)
}

fn fit_json<T: serde::Serialize + ?Sized>(
    items: &T,
    budget: usize,
    compress: bool,
) -> Result<Option<(String, usize)>, ServiceError> {
    let limit = if compress {
        // Standard padded base64 consumes four bytes for each three input bytes.
        budget.saturating_sub(ZSTD_PREFIX.len()) / 4 * 3
    } else {
        budget
    };
    let mut dest = LimitedBuffer {
        bytes: Vec::new(),
        limit,
        full: false,
    };
    let result = if compress {
        let encoder = zstd::stream::write::Encoder::new(&mut dest, 1).map_err(storage)?;
        let mut counted = CountRaw {
            inner: encoder,
            bytes: 0,
        };
        serde_json::to_writer(&mut counted, items)
            .map_err(std::io::Error::other)
            .and_then(|_| counted.inner.finish().map(|_| counted.bytes))
    } else {
        serde_json::to_writer(&mut dest, items)
            .map(|_| dest.bytes.len())
            .map_err(std::io::Error::other)
    };
    if dest.full {
        return Ok(None);
    }
    let raw = result.map_err(storage)?;
    let text = if compress {
        let mut text = String::with_capacity(ZSTD_PREFIX.len() + dest.bytes.len().div_ceil(3) * 4);
        text.push_str(ZSTD_PREFIX);
        STANDARD.encode_string(dest.bytes, &mut text);
        text
    } else {
        String::from_utf8(dest.bytes).map_err(storage)?
    };
    Ok(Some((text, raw)))
}

pub(super) struct Completed {
    hot: Option<StoredPayload>,
}
impl Completed {
    pub(super) fn prepare(
        input: &[Value],
        output: &[Value],
        parameters: Option<&Value>,
    ) -> Result<Self, ServiceError> {
        let items = transcript_items(input, output);
        for compress in [false, true] {
            let params = if let Some(value) = parameters {
                let raw_limit = if compress {
                    PARAMETER_COMPRESS_THRESHOLD_BYTES
                } else {
                    MAX_CHECKPOINT_BYTES
                };
                match fit_json(value, raw_limit, false)? {
                    Some((text, _)) => Some(text),
                    None if !compress => continue,
                    None => match fit_json(value, MAX_CHECKPOINT_BYTES, true)? {
                        Some((text, _)) => Some(text),
                        None => break,
                    },
                }
            } else {
                None
            };
            let p_len = params.as_ref().map_or(0, String::len);
            let Some(budget) = MAX_CHECKPOINT_BYTES.checked_sub(p_len) else {
                continue;
            };
            if let Some((transcript, _)) = fit_json(&items, budget, compress)? {
                let bytes = transcript.len() + p_len;
                return Ok(Self {
                    hot: Some(StoredPayload {
                        transcript,
                        parameters: params,
                        bytes,
                    }),
                });
            }
        }
        Ok(Self { hot: None })
    }

    pub fn publish(
        &self,
        transaction: &Transaction<'_>,
        binding: &Binding,
        generation: &Generation,
        thread: &str,
        response: &str,
    ) -> Result<(), ServiceError> {
        let Some(hot) = &self.hot else {
            return Ok(());
        };
        let created = timestamp();
        transaction
            .execute(
                "INSERT OR IGNORE INTO native_rebuild_checkpoints_v1
                    (caller,response,thread,account,generation,transcript,bytes,created,parameters)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![
                    binding.caller,
                    response,
                    thread,
                    binding.account_id,
                    generation.id,
                    hot.transcript,
                    hot.bytes as i64,
                    created,
                    hot.parameters
                ],
            )
            .map_err(storage)?;
        Ok(())
    }
}

#[cfg(test)]
mod bounded_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn bounded_hot_checkpoint_preserves_order_parameters_and_partial_transcript() {
        let input = [
            json!({"type":"message","content":"历史"}),
            json!({"type":"compaction_trigger"}),
            json!({"role":"user","content":[{"type":"input_image","image_url":"data:image/png;base64,QQ=="}]}),
        ];
        let output = [json!({"role":"assistant","content":"已完成"})];
        let settings = json!({"instructions":"保留原有指令","tools":[]});
        let expected = vec![input[0].clone(), input[2].clone(), output[0].clone()];
        let raw = Encoded::prepare(&input, &output, Some(&settings))
            .unwrap()
            .partial
            .unwrap();
        let hot = Completed::prepare(&input, &output, Some(&settings))
            .unwrap()
            .hot
            .unwrap();
        assert_eq!(hot.transcript, serde_json::to_string(&expected).unwrap());
        assert_eq!(hot.transcript, raw.transcript);
        assert_eq!(hot.parameters, raw.parameters);
        assert_eq!(hot.bytes, raw.bytes);
        assert_eq!(decode_transcript(&hot.transcript).unwrap(), expected);
    }

    #[test]
    fn bounded_hot_checkpoint_exact_limits_and_decodable_compression() {
        let data = json!({"role":"user","content":"abc中文".repeat(2000)});
        let items = [&data];
        for compressed in [false, true] {
            let (text, count) = fit_json(&items, MAX_CHECKPOINT_BYTES, compressed)
                .unwrap()
                .unwrap();
            assert_eq!(count, serde_json::to_vec(&items).unwrap().len());
            assert_eq!(decode_transcript(&text).unwrap(), [data.clone()]);
            assert!(fit_json(&items, text.len() - 1, compressed)
                .unwrap()
                .is_none());
            assert_eq!(
                fit_json(&items, text.len(), compressed).unwrap(),
                Some((text, count))
            );
        }
        let input = [json!({"role":"user","content":"z".repeat(MAX_CHECKPOINT_BYTES)})];
        let params = json!({"instructions":"a".repeat(PARAMETER_COMPRESS_THRESHOLD_BYTES)});
        let hot = Completed::prepare(&input, &[], Some(&params))
            .unwrap()
            .hot
            .unwrap();
        assert!(hot.transcript.starts_with(ZSTD_PREFIX));
        assert!(hot.bytes <= MAX_CHECKPOINT_BYTES);
        assert_eq!(decode_transcript(&hot.transcript).unwrap(), input);
        assert_eq!(
            decode_text(hot.parameters.as_deref().unwrap()).unwrap(),
            params.to_string()
        );
    }

    #[test]
    fn bounded_hot_checkpoint_skips_uncompressible_oversize_without_truncating_partial() {
        let mut random = vec![0u8; 7 * 1024 * 1024];
        let mut x = 2463534242u32;
        for b in &mut random {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            *b = x as u8;
        }
        let input = [json!({"role":"user","content":STANDARD.encode(&random)})];
        let raw = Encoded::prepare(&input, &[], None)
            .unwrap()
            .partial
            .unwrap();
        assert!(raw.transcript.len() > MAX_CHECKPOINT_BYTES);
        assert!(Completed::prepare(&input, &[], None).unwrap().hot.is_none());
        assert_eq!(decode_transcript(&raw.transcript).unwrap(), input);
        assert_eq!(raw.bytes, serde_json::to_vec(&input).unwrap().len());
    }

    #[test]
    fn partial_rows_preserve_raw_utf8_length_and_count_sqlite_characters() {
        let input = [json!({"role":"user","content":"视频分镜".repeat(9000)})];
        let settings = json!({"instructions":"测试".repeat(4800)});
        let row = Encoded::prepare(&input, &[], Some(&settings))
            .unwrap()
            .partial
            .unwrap();
        assert_eq!(
            row.bytes,
            serde_json::to_vec(&input).unwrap().len() + settings.to_string().len()
        );
        assert_eq!(decode_transcript(&row.transcript).unwrap(), input);
        assert_eq!(
            decode_text(row.parameters.as_ref().unwrap()).unwrap(),
            settings.to_string()
        );
        let small = json!("好");
        assert_eq!(fit_partial(&small, 3).unwrap().unwrap().1, 5);
        assert!(fit_partial(&small, 2).unwrap().is_none());
        let encoded = fit_partial(&input, 1024).unwrap().unwrap();
        assert!(fit_partial(&input, encoded.0.len() - 1).unwrap().is_none());
        assert_eq!(fit_partial(&input, encoded.0.len()).unwrap(), Some(encoded));
    }

    #[test]
    fn giant_repetitive_parameters_still_round_trip_across_both_cache_types() {
        let settings = json!({"instructions":"xyz".repeat(MAX_CHECKPOINT_BYTES / 3 + 1)});
        let hot = Completed::prepare(&[], &[], Some(&settings))
            .unwrap()
            .hot
            .unwrap();
        let partial = Encoded::prepare(&[], &[], Some(&settings))
            .unwrap()
            .partial
            .unwrap();
        // A large combined checkpoint compresses its entire transcript.
        // Partial rows decide independently for the transcript and options.
        assert!(hot.transcript.starts_with(ZSTD_PREFIX));
        assert_eq!(partial.transcript, "[]");
        for row in [hot, partial] {
            let raw = row.parameters.unwrap();
            assert!(raw.starts_with(ZSTD_PREFIX));
            assert_eq!(decode_text(&raw).unwrap(), settings.to_string());
            assert_eq!(
                decode_transcript(&row.transcript).unwrap(),
                Vec::<Value>::new()
            );
        }
    }
}
