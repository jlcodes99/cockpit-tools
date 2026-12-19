//! Self-contained, strictly bounded hot-cache checkpoints.
//!
//! Normal turns (`<= MAX_CHECKPOINT_BYTES`) are stored as plain JSON text for
//! zero-overhead reads; oversized repetitive turns are transparently compressed
//! into a single self-contained `zstd:<base64>` cell so no external chunk table
//! (`native_rebuild_items_v1`) or manifest archive (`native_rebuild_history_v1`)
//! is ever needed.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::io::{self, Write};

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

// Stop serializing as soon as the compressed representation cannot fit.
struct LimitedBuffer {
    bytes: Vec<u8>,
    limit: usize,
}

impl Write for LimitedBuffer {
    fn write(&mut self, part: &[u8]) -> io::Result<usize> {
        if part.len() > self.limit.saturating_sub(self.bytes.len()) {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.bytes.extend_from_slice(part);
        Ok(part.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

// serde_json scans a string for escapes before it calls Write. Restarting
// serialization after a failed plain write scans a giant tool result twice.
// Instead, send the existing prefix through zstd once and continue in place.
struct JsonCell {
    plain: Vec<u8>,
    plain_limit: usize,
    compressed_budget: usize,
    encoder: Option<zstd::stream::write::Encoder<'static, LimitedBuffer>>,
    raw_bytes: usize,
}

impl JsonCell {
    fn encode<T: serde::Serialize + ?Sized>(
        value: &T,
        plain_limit: usize,
        compressed_budget: usize,
    ) -> io::Result<Self> {
        let mut cell = Self {
            plain: Vec::new(),
            plain_limit,
            compressed_budget,
            encoder: None,
            raw_bytes: 0,
        };
        serde_json::to_writer(&mut cell, value)?;
        Ok(cell)
    }

    fn compress(&mut self) -> io::Result<()> {
        if self.encoder.is_none() {
            // Standard padded base64 consumes four bytes per three input bytes.
            let limit = self.compressed_budget.saturating_sub(ZSTD_PREFIX.len()) / 4 * 3;
            let dest = LimitedBuffer {
                bytes: Vec::new(),
                limit,
            };
            let mut encoder = zstd::stream::write::Encoder::new(dest, 1)?;
            encoder.write_all(&std::mem::take(&mut self.plain))?;
            self.encoder = Some(encoder);
        }
        Ok(())
    }

    fn finish(self) -> io::Result<String> {
        let Some(encoder) = self.encoder else {
            return String::from_utf8(self.plain).map_err(io::Error::other);
        };
        let bytes = encoder.finish()?.bytes;
        let mut text = String::with_capacity(ZSTD_PREFIX.len() + bytes.len().div_ceil(3) * 4);
        text.push_str(ZSTD_PREFIX);
        STANDARD.encode_string(bytes, &mut text);
        Ok(text)
    }
}

impl Write for JsonCell {
    fn write(&mut self, part: &[u8]) -> io::Result<usize> {
        if part.len() > self.plain_limit.saturating_sub(self.raw_bytes) {
            self.compress()?;
        }
        if let Some(encoder) = &mut self.encoder {
            encoder.write_all(part)?;
        } else {
            self.plain.extend_from_slice(part);
        }
        self.raw_bytes += part.len();
        Ok(part.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        match &mut self.encoder {
            Some(encoder) => encoder.flush(),
            None => Ok(()),
        }
    }
}

// Only our size limit is a cache miss. Propagate serialization and zstd errors,
// including errors raised by the final flush.
fn within_budget<T>(result: io::Result<T>) -> Result<Option<T>, ServiceError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::FileTooLarge => Ok(None),
        Err(e) => Err(storage(e)),
    }
}

fn fit_partial<T: serde::Serialize + ?Sized>(
    value: &T,
    budget: usize,
) -> Result<Option<(String, usize)>, ServiceError> {
    within_budget(
        JsonCell::encode(value, PARTIAL_COMPRESS_THRESHOLD_BYTES, budget).and_then(|cell| {
            let raw = cell.raw_bytes;
            let text = cell.finish()?;
            if raw <= PARTIAL_COMPRESS_THRESHOLD_BYTES && text.chars().count() > budget {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            Ok((text, raw))
        }),
    )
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
        Ok(Self {
            hot: within_budget(Self::encode(&items, parameters))?,
        })
    }

    fn encode(items: &[&Value], parameters: Option<&Value>) -> io::Result<StoredPayload> {
        let mut params = parameters
            .map(|value| JsonCell::encode(value, MAX_CHECKPOINT_BYTES, MAX_CHECKPOINT_BYTES))
            .transpose()?;
        let raw_params = params.as_ref().map_or(0, |p| p.raw_bytes);
        let remaining = MAX_CHECKPOINT_BYTES.saturating_sub(raw_params);
        // When the combined raw size is too large, always compress the
        // transcript. Only parameters above 64 KiB change format with it.
        let packed_limit = if raw_params > PARAMETER_COMPRESS_THRESHOLD_BYTES {
            MAX_CHECKPOINT_BYTES
        } else {
            remaining
        };
        let transcript = JsonCell::encode(items, remaining, packed_limit)?;
        if transcript.encoder.is_some() && raw_params > PARAMETER_COMPRESS_THRESHOLD_BYTES {
            if let Some(p) = &mut params {
                p.compress()?;
            }
        }
        let parameters = params.map(JsonCell::finish).transpose()?;
        let transcript = transcript.finish()?;
        let bytes = transcript.len() + parameters.as_ref().map_or(0, String::len);
        if bytes > MAX_CHECKPOINT_BYTES {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        Ok(StoredPayload {
            transcript,
            parameters,
            bytes,
        })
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
        let raw = serde_json::to_string(&items).unwrap();
        let fit = |plain_limit, budget| {
            within_budget(
                JsonCell::encode(&items, plain_limit, budget).and_then(|cell| {
                    assert_eq!(cell.raw_bytes, raw.len());
                    cell.finish()
                }),
            )
            .unwrap()
        };
        assert_eq!(fit(raw.len(), 0).as_deref(), Some(raw.as_str()));
        let compressed = fit(raw.len() - 1, MAX_CHECKPOINT_BYTES).unwrap();
        assert!(compressed.starts_with(ZSTD_PREFIX));
        assert_eq!(
            decode_transcript(&compressed).unwrap(),
            std::slice::from_ref(&data)
        );
        assert!(fit(raw.len() - 1, compressed.len() - 1).is_none());
        assert_eq!(fit(raw.len() - 1, compressed.len()), Some(compressed));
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
    fn large_tool_results_switch_to_compression_without_restarting_serialization() {
        struct Once<'a>(&'a Value, std::cell::Cell<bool>);
        impl serde::Serialize for Once<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                assert!(
                    !self.1.replace(true),
                    "serialized the entire tool result twice"
                );
                self.0.serialize(serializer)
            }
        }
        let result = json!({"type":"function_call_output","output":format!(
            "{}\n\"\\{}尾", "界".repeat(1300), "x".repeat(MAX_CHECKPOINT_BYTES)
        )});
        let once = Once(&result, std::cell::Cell::new(false));
        let (text, raw) = fit_partial(&once, 1024 * 1024).unwrap().unwrap();
        let expected = result.to_string();
        assert_eq!(raw, expected.len());
        assert_eq!(decode_text(&text).unwrap(), expected);
        let hot = Completed::prepare(std::slice::from_ref(&result), &[], None)
            .unwrap()
            .hot
            .unwrap();
        assert_eq!(decode_transcript(&hot.transcript).unwrap(), [result]);
    }

    #[test]
    fn partial_switch_counts_escaped_bytes_and_propagates_real_errors() {
        // Each newline occupies two bytes in JSON, plus two surrounding quotes.
        let exact = Value::String("\n".repeat(PARTIAL_COMPRESS_THRESHOLD_BYTES / 2 - 1));
        let (text, bytes) = fit_partial(&exact, PARTIAL_COMPRESS_THRESHOLD_BYTES)
            .unwrap()
            .unwrap();
        assert_eq!(bytes, PARTIAL_COMPRESS_THRESHOLD_BYTES);
        assert_eq!(text, exact.to_string());
        let over = Value::String(format!("{}x", exact.as_str().unwrap()));
        let (text, bytes) = fit_partial(&over, PARTIAL_COMPRESS_THRESHOLD_BYTES)
            .unwrap()
            .unwrap();
        assert_eq!(bytes, PARTIAL_COMPRESS_THRESHOLD_BYTES + 1);
        assert!(text.starts_with(ZSTD_PREFIX));
        assert_eq!(decode_text(&text).unwrap(), over.to_string());
        assert!(fit_partial(&over, ZSTD_PREFIX.len()).unwrap().is_none());

        struct Invalid;
        impl serde::Serialize for Invalid {
            fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
                Err(serde::ser::Error::custom("invalid checkpoint"))
            }
        }
        assert!(fit_partial(&Invalid, MAX_CHECKPOINT_BYTES).is_err());
    }

    #[test]
    fn completed_combined_boundary_preserves_parameter_threshold_and_raw_json() {
        for parameter_size in [
            PARAMETER_COMPRESS_THRESHOLD_BYTES,
            PARAMETER_COMPRESS_THRESHOLD_BYTES + 1,
        ] {
            let params = Value::String("p".repeat(parameter_size - 2));
            // Account for two quotes and the enclosing array brackets.
            let size = MAX_CHECKPOINT_BYTES - parameter_size - 4;
            let input = [Value::String("r".repeat(size))];
            let hot = Completed::prepare(&input, &[], Some(&params))
                .unwrap()
                .hot
                .unwrap();
            assert_eq!(hot.bytes, MAX_CHECKPOINT_BYTES);
            assert_eq!(hot.transcript, serde_json::to_string(&input).unwrap());
            assert_eq!(hot.parameters.unwrap(), params.to_string());

            let input = [Value::String("r".repeat(size + 1))];
            let hot = Completed::prepare(&input, &[], Some(&params))
                .unwrap()
                .hot
                .unwrap();
            let settings = hot.parameters.unwrap();
            assert_eq!(
                settings.starts_with(ZSTD_PREFIX),
                parameter_size > PARAMETER_COMPRESS_THRESHOLD_BYTES
            );
            assert!(hot.transcript.starts_with(ZSTD_PREFIX));
            assert_eq!(decode_text(&settings).unwrap(), params.to_string());
            assert_eq!(decode_transcript(&hot.transcript).unwrap(), input);
        }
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
