//! A native /compact handle alone cannot restore a deleted ACP session. Seal
//! the supplied conversation into the Responses compaction item, with a local
//! key scoped to this caller/thread. No plaintext transcript in the checkpoint.
use aes_gcm::{
    aead::{rand_core::RngCore, Aead, KeyInit, OsRng, Payload},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::{json, Value};
use std::{collections::VecDeque, io::Read, sync::Arc};

use super::{
    antigravity_session::{storage_error, SessionFiles},
    contract::ServiceError,
    request_metrics::json_bytes,
};

const PREFIX: &str = "acp1.";
const BYTES: usize = 8 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Transcript {
    items: VecDeque<(usize, Arc<Value>)>,
    bytes: usize,
}

impl Transcript {
    pub fn extend(&mut self, items: &[Value]) {
        for item in items {
            if matches!(item["type"].as_str(), Some("reasoning" | "image_generation_call")) || item["phase"] == "commentary" {
                continue;
            }
            // A single base64 file or command output can exceed the entire
            // cache. Never evict all preceding dialogue for an item that
            // would itself be immediately evicted. Receipt hashes still use
            // the original, unabridged input.
            let mut len = json_bytes(item) + 1;
            let item = if len >= BYTES {
                let Some(record) = oversized_record(item) else { continue };
                len = json_bytes(&record) + 1;
                if len >= BYTES { continue; }
                record
            } else { item.clone() };
            self.bytes += len;
            self.items.push_back((len, Arc::new(item)));
            while self.bytes >= BYTES {
                if let Some((size, _)) = self.items.pop_front() {
                    self.bytes -= size;
                } else {
                    break;
                }
            }
        }
    }

    pub fn snapshot(&self) -> Vec<Arc<Value>> {
        self.items.iter().map(|(_, v)| v.clone()).collect()
    }
}

fn oversized_record(item: &Value) -> Option<Value> {
    let field = match item["type"].as_str().unwrap_or("message") {
        "message" => "content",
        "function_call_output" | "custom_tool_call_output" => "output",
        "function_call" => "arguments",
        "custom_tool_call" => "input",
        _ => return None,
    };
    let source = &item[field];
    let text = source.as_str().map(std::borrow::Cow::Borrowed).unwrap_or_else(|| {
        let parts = source.as_array().into_iter().flatten()
            .filter_map(|part| part["text"].as_str()).collect::<Vec<_>>();
        std::borrow::Cow::Owned(format!("{}\n[Oversized content omitted]", parts.join("\n")))
    });
    let mut record = json!({});
    for key in ["type", "role", "name", "namespace", "call_id"] {
        if let Some(value) = item.get(key) {
            record[key] = value.clone();
        }
    }
    record[field] = json!(super::acp_prompt::excerpt(&text, 64 * 1024));
    Some(record)
}

fn cipher(files: &SessionFiles, create: bool) -> Result<Aes256Gcm, ServiceError> {
    let path = files.dir.join("compaction.key");
    if create && !path.exists() {
        let mut key = [0; 32];
        OsRng.fill_bytes(&mut key);
        crate::modules::atomic_write::write_secret_string_atomic_if_absent(
            &path,
            &URL_SAFE_NO_PAD.encode(key),
        )
        .map_err(|_| storage_error())?;
    }
    let key = std::fs::read_to_string(path).map_err(|error| {
        if !create && error.kind() == std::io::ErrorKind::NotFound { invalid() } else { storage_error() }
    })?;
    let bytes = URL_SAFE_NO_PAD
        .decode(key.trim())
        .map_err(|_| storage_error())?;
    Aes256Gcm::new_from_slice(&bytes).map_err(|_| storage_error())
}

fn invalid() -> ServiceError {
    ServiceError::new(
        409,
        "acp_compaction_context_invalid",
        "Could not restore the compressed context for this Codex thread",
    )
}

fn expand_with(items: &[Value], key: &Aes256Gcm, owner: &str) -> Result<Vec<Value>, ServiceError> {
    let Some(index) = items.iter().rposition(|i| {
        i["type"] == "compaction"
            && i["encrypted_content"]
                .as_str()
                .is_some_and(|s| s.starts_with(PREFIX))
    }) else {
        return Ok(items.to_vec());
    };
    let raw = &items[index]["encrypted_content"].as_str().unwrap()[PREFIX.len()..];
    let data = URL_SAFE_NO_PAD.decode(raw).map_err(|_| invalid())?;
    if data.len() < 28 {
        return Err(invalid());
    }
    let compressed = key
        .decrypt(
            Nonce::from_slice(&data[..12]),
            Payload {
                msg: &data[12..],
                aad: owner.as_bytes(),
            },
        )
        .map_err(|_| invalid())?;
    let mut content = Vec::new();
    zstd::Decoder::new(&compressed[..])
        .map_err(|_| invalid())?
        .take((BYTES + 1) as u64)
        .read_to_end(&mut content)
        .map_err(|_| invalid())?;
    if content.len() > BYTES {
        return Err(invalid());
    }
    let mut old: Vec<Value> = serde_json::from_slice(&content).map_err(|_| invalid())?;
    old.extend_from_slice(&items[index + 1..]);
    Ok(old)
}

// Recovery data can be cleared independently of the original Codex chat.
// Never use content that failed authentication. Keep messages after the
// unavailable compaction boundary, including subsequent tool results.
fn available(items: &[Value], result: Result<Vec<Value>, ServiceError>) -> Result<Vec<Value>, ServiceError> {
    match result {
        Err(error) if error.code == "acp_compaction_context_invalid" => {
            let Some(index) = items.iter().rposition(|item| item["type"] == "compaction") else {
                return Err(error);
            };
            crate::modules::logger::log_warn("ACP compacted history unavailable, retaining only the newer messages");
            Ok(items[index + 1..].to_vec())
        }
        other => other,
    }
}

pub(super) async fn expand(
    files: SessionFiles,
    owner: String,
    items: Vec<Value>,
) -> Result<Vec<Value>, ServiceError> {
    if !items.iter().any(|i| {
        i["type"] == "compaction"
            && i["encrypted_content"]
                .as_str()
                .is_some_and(|s| s.starts_with(PREFIX))
    }) {
        return Ok(items);
    }
    tokio::task::spawn_blocking(move || {
        let result = cipher(&files, false).and_then(|key| expand_with(&items, &key, &owner));
        available(&items, result)
    })
        .await
        .map_err(|_| storage_error())?
}

// Codex may submit the entire conversation or only the tail for /compact.
// Anchor at the last saved user turn. Message IDs and text block types can
// change when the client serializes the same turn again.
fn compaction_source(history: Vec<Arc<Value>>, input: Vec<Value>) -> Vec<Value> {
    use super::workbuddy_delegate_runtime::semantic;

    if history.is_empty() || input.iter().any(|i| i["type"] == "compaction") {
        return input;
    }
    let mut saved: Vec<_> = history.into_iter().map(Arc::unwrap_or_clone).collect();
    if !input.iter().any(|i| i["role"] == "user") {
        return saved;
    }
    let mut remaining = input;
    if let Some(last) = saved.iter().rposition(|i| i["role"] == "user") {
        let anchor = semantic(&saved[last]);
        if let Some(at) = remaining
            .iter()
            .rposition(|i| i["role"] == "user" && semantic(i) == anchor)
        {
            // Keep the longer prefix and suffix, even when the caller only
            // supplied that last user message without the reply or tools.
            if at >= last && saved[0]["type"] != "compaction" {
                if remaining.len() - at < saved.len() - last {
                    remaining.extend(saved.drain(last + remaining.len() - at..));
                }
                return remaining;
            }
            if remaining.len() - at > saved.len() - last {
                saved.truncate(last);
                saved.extend(remaining.drain(at..));
            }
            return saved;
        }
    }
    saved.extend(remaining);
    saved
}

pub(super) async fn seal(
    files: SessionFiles,
    owner: String,
    history: Vec<Arc<Value>>,
    input: Vec<Value>,
    summary: Option<String>,
) -> Result<String, ServiceError> {
    tokio::task::spawn_blocking(move || {
        let key = cipher(&files, true)?;
        let source = compaction_source(history, input);
        let mut items = available(&source, expand_with(&source, &key, &owner))?;
        if let Some(summary) = summary.filter(|s| !s.trim().is_empty()) {
            items.push(json!({"role":"assistant","content":summary}));
        }
        let mut window = Transcript::default();
        window.extend(&items);
        let parts: Vec<_> = window.items.iter().map(|(_, v)| v.as_ref()).collect();
        let payload = serde_json::to_vec(&parts).map_err(|_| invalid())?;
        let compressed = zstd::encode_all(&payload[..], 3).map_err(|_| storage_error())?;
        let mut nonce = [0; 12];
        OsRng.fill_bytes(&mut nonce);
        let encrypted = key
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &compressed,
                    aad: owner.as_bytes(),
                },
            )
            .map_err(|_| storage_error())?;
        let mut blob = nonce.to_vec();
        blob.extend(encrypted);
        Ok(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(blob)))
    })
    .await
    .map_err(|_| storage_error())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn acp_oversized_files_and_tool_results_do_not_empty_the_conversation() {
        let mut history = Transcript::default();
        history.extend(&[
            json!({"role":"user","content":"original instructions"}),
            json!({"role":"user","content":[{"type":"input_text","text":"current task"},
                {"type":"input_file","file_data":"Y".repeat(BYTES)}]}),
            json!({"type":"function_call_output","call_id":"call_wb_large",
                "output":format!("start {} end","数".repeat(BYTES/3+1))}),
        ]);
        let snapshot = history.snapshot();
        assert_eq!(snapshot.len(), 3);
        assert_eq!(snapshot[0]["content"], "original instructions");
        assert!(snapshot[1]["content"].as_str().unwrap().contains("current task"));
        assert_eq!(snapshot[2]["call_id"], "call_wb_large");
        let result = snapshot[2]["output"].as_str().unwrap();
        assert!(result.starts_with("start ") && result.ends_with(" end") && result.contains("omitted"));
        assert!(history.bytes < BYTES);
    }

    #[tokio::test]
    async fn acp_compaction_preserves_the_saved_turn_when_codex_only_sends_a_tail() {
        let root = tempfile::tempdir().unwrap();
        let files = SessionFiles::new(root.path(), "key", "thread");
        let mut history = Transcript::default();
        let saved = vec![
            json!({"role":"system","content":"system rule"}),
            json!({"role":"user","content":"original query"}),
            json!({"role":"assistant","content":"answer"}),
        ];
        history.extend(&saved);
        let tail = json!({"type":"message","role":"user","id":"changed","content":[{"type":"input_text","text":"original query"}]});
        let capsule = seal(
            files.clone(),
            "owner".into(),
            history.snapshot(),
            vec![tail],
            None,
        )
        .await
        .unwrap();
        let restored = expand(
            files,
            "owner".into(),
            vec![json!({"type":"compaction","encrypted_content":capsule})],
        )
        .await
        .unwrap();
        assert_eq!(restored, saved);
        assert_eq!(compaction_source(history.snapshot(), saved.clone()), saved);
        let next = json!({"role":"user","content":"another query"});
        let merged = compaction_source(history.snapshot(), vec![next.clone()]);
        assert_eq!(&merged[..3], &saved);
        assert_eq!(merged[3], next);
    }

    #[tokio::test]
    async fn acp_compaction_restores_content_only_for_its_owner_without_nested_capsules() {
        let root = tempfile::tempdir().unwrap();
        let files = SessionFiles::new(root.path(), "key", "thread");
        let origin = json!({"role":"user","content":"keep this context"});
        let mut input = vec![origin.clone()];
        for _ in 0..2 {
            let data = seal(files.clone(), "owner".into(), vec![], input, None)
                .await
                .unwrap();
            assert!(!data.contains("keep this context"));
            input = vec![
                json!({"type":"compaction","encrypted_content":data}),
                json!({"role":"user","content":"next"}),
            ];
        }
        let restored = expand(files.clone(), "owner".into(), input.clone())
            .await
            .unwrap();
        assert_eq!(restored.len(), 3);
        assert_eq!(restored[0], origin);
        assert!(expand_with(&input, &cipher(&files, false).unwrap(), "another").is_err());
        let tail = expand(files, "another".into(), input.clone()).await.unwrap();
        assert_eq!(tail, input[1..]);
    }
}
