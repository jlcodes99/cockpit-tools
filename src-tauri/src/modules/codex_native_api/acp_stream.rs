//! ACP display updates shared by both native agents and both Responses transports.
use std::{
    convert::Infallible,
    future::Future,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use axum::{
    body::{to_bytes, Body, Bytes},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::Response,
};
use futures_util::stream;
use serde_json::{json, Value};
use tokio::{sync::mpsc, time::Instant};

use super::{
    contract::ServiceError, server::downstream_response, workbuddy_delegate_protocol as protocol,
};

const FLUSH_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Assistant,
    Completion,
    Reasoning,
}

struct Segment {
    id: String,
    source: Option<String>,
    kind: Kind,
    text: String,
    phase: Option<&'static str>,
    sent: usize,
    flush_at: Option<Instant>,
}

impl Segment {
    fn item(&self, completed: bool) -> Value {
        let status = if completed {
            "completed"
        } else {
            "in_progress"
        };
        if self.kind == Kind::Reasoning {
            let summary = if completed {
                vec![json!({"type":"summary_text","text":self.text})]
            } else {
                vec![]
            };
            return json!({"id":self.id,"type":"reasoning","status":status,"summary":summary});
        }
        let content = if completed {
            vec![json!({"type":"output_text","text":self.text,"annotations":[]})]
        } else {
            vec![]
        };
        let mut item = json!({"id":self.id,"type":"message","role":"assistant","status":status,"content":content});
        if let Some(phase) = self.phase {
            item["phase"] = json!(phase);
        }
        item
    }

    fn emit(&mut self, index: usize, close: bool, events: &mut Vec<Value>) {
        let reasoning = self.kind == Kind::Reasoning;
        if self.sent == 0 {
            events.push(json!({"type":"response.output_item.added","output_index":index,"item":self.item(false)}));
            let part = if reasoning {
                json!({"type":"response.reasoning_summary_part.added","item_id":self.id,"output_index":index,
                    "summary_index":0,"part":{"type":"summary_text","text":""}})
            } else {
                json!({"type":"response.content_part.added","item_id":self.id,"output_index":index,
                    "content_index":0,"part":{"type":"output_text","text":"","annotations":[]}})
            };
            events.push(part);
        }
        if let Some(text) = self.text.get(self.sent..).filter(|text| !text.is_empty()) {
            let delta = if reasoning {
                json!({"type":"response.reasoning_summary_text.delta","item_id":self.id,
                    "output_index":index,"summary_index":0,"delta":text})
            } else {
                json!({"type":"response.output_text.delta","item_id":self.id,
                    "output_index":index,"content_index":0,"delta":text})
            };
            events.push(delta);
            self.sent = self.text.len();
            self.flush_at = Some(Instant::now() + FLUSH_INTERVAL);
        }
        if close {
            let item = self.item(true);
            if reasoning {
                events.push(
                    json!({"type":"response.reasoning_summary_text.done","item_id":self.id,
                    "output_index":index,"summary_index":0,"text":self.text}),
                );
                events.push(
                    json!({"type":"response.reasoning_summary_part.done","item_id":self.id,
                    "output_index":index,"summary_index":0,"part":item["summary"][0]}),
                );
            } else {
                events.push(json!({"type":"response.output_text.done","item_id":self.id,
                    "output_index":index,"content_index":0,"text":self.text}));
                events.push(
                    json!({"type":"response.content_part.done","item_id":self.id,
                    "output_index":index,"content_index":0,"part":item["content"][0]}),
                );
            }
            events
                .push(json!({"type":"response.output_item.done","output_index":index,"item":item}));
        }
    }
}

#[derive(Default)]
pub(super) struct Display {
    segments: Vec<Segment>,
    open: usize,
    // Buffer only a possible leading desktop completion directive. Ordinary
    // text is still published on its first chunk.
    candidate: String,
    candidate_source: Option<String>,
    marker: Option<String>,
}

fn display_text(content: &Value) -> String {
    if let Some(parts) = content.as_array() {
        return parts
            .iter()
            .map(display_text)
            .collect::<Vec<_>>()
            .join("\n");
    }
    if content["type"] == "content" {
        return display_text(&content["content"]);
    }
    match content["type"].as_str() {
        Some("resource_link") => {
            let label = content["title"]
                .as_str()
                .or_else(|| content["name"].as_str())
                .unwrap_or("resource");
            return format!("{} {}", label, content["uri"].as_str().unwrap_or_default());
        }
        Some("resource") => {
            return content["resource"]["text"]
                .as_str()
                .or_else(|| content["resource"]["uri"].as_str())
                .unwrap_or_default()
                .to_string()
        }
        Some("image")
            if content["uri"]
                .as_str()
                .is_some_and(|url| url.starts_with("https://")) =>
        {
            return format!("![image]({})", content["uri"].as_str().unwrap())
        }
        _ => {}
    }
    content["text"]
        .as_str()
        .or_else(|| content.as_str())
        .unwrap_or_default()
        .to_owned()
}

const BROWSER_COMPLETE: &str = "::browser-complete{";

fn completion_line(text: &str) -> Option<&str> {
    let first = text.lines().next()?.trim();
    let title = first
        .strip_prefix(BROWSER_COMPLETE)?
        .strip_suffix('}')?
        .trim()
        .strip_prefix("title=")?;
    let title = serde_json::from_str::<String>(title).ok()?;
    (!title.trim().is_empty()).then_some(first)
}

impl Display {
    fn finish_candidate(&mut self) {
        if self.candidate.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.candidate);
        let source = self.candidate_source.take();
        if let Some(marker) = completion_line(&text) {
            self.push(
                Kind::Completion,
                marker.to_owned(),
                source.as_deref(),
                false,
                Some("commentary"),
            );
        } else {
            self.push(Kind::Assistant, text, source.as_deref(), false, None);
        }
    }

    pub fn has_answer(&self) -> bool {
        !self.candidate.trim().is_empty() || self.segments.iter().any(|s|
            s.kind == Kind::Assistant && s.phase != Some("commentary") && !s.text.trim().is_empty())
    }

    pub fn before_tools(&mut self) {
        self.finish_candidate();
        for segment in &mut self.segments[self.open..] {
            if segment.kind == Kind::Assistant && segment.phase.is_none() {
                segment.phase = Some("commentary");
            }
        }
    }

    /// WorkBuddy reports internal compaction through the assistant channel.
    /// None signals activity without adding visible output or starting generation.
    pub fn append_update(&mut self, update: &Value, antigravity: bool) -> Option<usize> {
        if !antigravity
            && matches!(
                update["sessionUpdate"].as_str(),
                Some("agent_message_chunk" | "agent_message")
            )
            && update["_meta"]["codebuddy.ai/isCompactInternal"].as_bool() == Some(true)
        {
            return None;
        }
        Some(self.append(update))
    }

    fn append(&mut self, update: &Value) -> usize {
        let event = update["sessionUpdate"].as_str().unwrap_or_default();
        let (kind, text, source) = match event {
            "agent_message_chunk" | "agent_message" | "agent_thought_chunk" | "agent_thought" => {
                let kind = if event.starts_with("agent_thought") {
                    Kind::Reasoning
                } else {
                    Kind::Assistant
                };
                (
                    kind,
                    display_text(&update["content"]),
                    update["messageId"].as_str(),
                )
            }
            // Tool notifications can contain partial arguments and raw results.
            // Codex presents the actual call through its native tool item.
            _ => return 0,
        };
        if text.is_empty() {
            return 0;
        }
        let snapshot = matches!(event, "agent_message" | "agent_thought");
        let size = text.len();
        let mut phase = match update["phase"]
            .as_str()
            .or_else(|| update["_meta"]["phase"].as_str())
        {
            Some("commentary") => Some("commentary"),
            Some("partial_answer") => Some("partial_answer"),
            Some("final_answer") => Some("final_answer"),
            _ => None,
        };
        if !self.candidate.is_empty()
            && (kind != Kind::Assistant || self.candidate_source.as_deref() != source)
        {
            self.finish_candidate();
        }
        let mut text = text;
        if kind == Kind::Assistant {
            if self.marker.is_some()
                && phase == Some("commentary")
                && self
                    .segments
                    .last()
                    .is_some_and(|s| s.source.as_deref() == source)
            {
                phase = None;
            }
            let new_message = self.segments[self.open..].last().is_none_or(|last| {
                last.kind != kind || last.source.as_deref() != source || last.phase != phase
            });
            if let Some(marker) = self.marker.as_ref().filter(|_| snapshot) {
                if let Some(rest) = text.trim_start().strip_prefix(marker) {
                    text = rest.trim_start_matches(['\r', '\n']).to_owned();
                }
            }
            if new_message || !self.candidate.is_empty() {
                if snapshot {
                    self.candidate.clear();
                }
                if !self.candidate.is_empty() {
                    self.candidate.push_str(&text);
                    text = std::mem::take(&mut self.candidate);
                }
                let prefix = text.trim_start();
                if !prefix.contains('\n')
                    && (BROWSER_COMPLETE.starts_with(prefix)
                        || prefix.starts_with(BROWSER_COMPLETE))
                {
                    self.candidate = text;
                    self.candidate_source = source.map(str::to_owned);
                    return size;
                }
                if let Some(marker) = completion_line(prefix) {
                    self.marker = Some(marker.to_owned());
                    self.push(
                        Kind::Completion,
                        marker.to_owned(),
                        source,
                        false,
                        Some("commentary"),
                    );
                    phase = None;
                    text = prefix
                        .split_once('\n')
                        .map(|(_, rest)| rest.trim_start_matches(['\n', '\r']))
                        .unwrap_or_default()
                        .to_owned();
                } else if self.marker.is_some() && new_message {
                    text = text.trim_start_matches(['\r', '\n']).to_owned();
                }
            }
        }
        if text.is_empty() {
            return size;
        }
        self.push(kind, text, source, snapshot, phase)
    }

    fn push(
        &mut self,
        kind: Kind,
        text: String,
        source: Option<&str>,
        snapshot: bool,
        phase: Option<&'static str>,
    ) -> usize {
        if let Some(last) = self.segments[self.open..].last_mut().filter(|last| {
            last.kind == kind
                && last.source.as_deref() == source
                && (last.phase == phase || snapshot && last.phase.is_none())
        }) {
            if phase.is_some() {
                last.phase = phase;
            }
            if !snapshot {
                last.text.push_str(&text);
                return text.len();
            }
            if text == last.text {
                return 0;
            }
            if last.sent == 0 || text.starts_with(&last.text[..last.sent]) {
                let growth = text.len().saturating_sub(last.text.len());
                last.text = text;
                return growth;
            }
            // A final corrected snapshot supersedes the streamed prefix.
            last.sent = text.len();
            last.text = text;
            return last.text.len();
        }
        let prefix = if kind == Kind::Reasoning { "rs" } else { "msg" };
        let size = text.len();
        self.segments.push(Segment {
            id: format!("{prefix}_wb_{}", uuid::Uuid::new_v4().simple()),
            source: source.map(str::to_owned),
            kind,
            text,
            phase,
            sent: 0,
            flush_at: None,
        });
        size
    }

    // agy can finish with end_turn even when its only assistant message is
    // a terminal notice. Hold a possible prefix until we can distinguish an
    // exact notice from ordinary prose, including a quoted error example.
    pub fn notice_candidate(&self) -> Option<&str> {
        use super::antigravity_acp::{INDIVIDUAL_QUOTA, MISSING_MODEL};
        let segment = self.segments.last()?;
        if segment.kind != Kind::Assistant || segment.sent != 0 { return None; }
        let text = segment.text.trim();
        if text.len() > 200 { return None; }
        let quota = self.segments.len() == 1
            && (INDIVIDUAL_QUOTA.starts_with(text) || text.starts_with(INDIVIDUAL_QUOTA));
        let executor = (MISSING_MODEL.starts_with(text) || text.starts_with(MISSING_MODEL))
            && self.segments[..self.segments.len()-1].iter().all(|s| s.kind == Kind::Reasoning);
        (quota || executor).then_some(text)
    }

    pub fn flush(&mut self, terminal: bool) -> Batch {
        if terminal {
            self.finish_candidate();
        }
        let mut batch = Batch::default();
        while self.open < self.segments.len() {
            let close = terminal || self.open + 1 < self.segments.len();
            let last_index = self.segments.len() - 1;
            let segment = &mut self.segments[self.open];
            if close && segment.kind == Kind::Assistant && segment.phase.is_none() {
                segment.phase = Some(if terminal && self.open == last_index {
                    "final_answer"
                } else {
                    "commentary"
                });
            }
            if !close && segment.sent == segment.text.len() {
                break;
            }
            if !close
                && segment
                    .flush_at
                    .is_some_and(|deadline| deadline > Instant::now())
            {
                batch.deadline = segment.flush_at;
                break;
            }
            segment.emit(self.open, close, &mut batch.events);
            if !close {
                break;
            }
            self.open += 1;
        }
        batch
    }

    pub fn take_items(&mut self) -> Vec<Value> {
        self.finish_candidate();
        self.marker = None;
        self.open = 0;
        let last = self.segments.len().saturating_sub(1);
        self.segments
            .drain(..)
            .enumerate()
            .map(|(index, mut segment)| {
                if segment.phase.is_none() && segment.kind == Kind::Assistant {
                    segment.phase = Some(if index == last {
                        "final_answer"
                    } else {
                        "commentary"
                    });
                }
                segment.item(true)
            })
            .collect()
    }
}

#[derive(Default)]
pub(super) struct Batch {
    pub events: Vec<Value>,
    pub deadline: Option<Instant>,
}

pub(super) struct Progress {
    pub activity: std::sync::OnceLock<super::acp_activity::Activity>,
    pending_notice: std::sync::Mutex<Option<String>>,
    pub response_id: String,
    sender: mpsc::Sender<Vec<Value>>,
    started: AtomicBool,
    first_output: std::sync::OnceLock<std::time::Instant>,
}

pub(super) fn notice_events(text: String) -> Vec<Value> {
    let mut segment = Segment {
        id: format!("msg_cockpit_switch_{}", uuid::Uuid::new_v4().simple()),
        kind: Kind::Assistant,
        source: None,
        text,
        phase: Some("commentary"),
        sent: 0,
        flush_at: None,
    };
    let mut events = vec![];
    segment.emit(0, true, &mut events);
    events
}

impl Progress {
    pub fn phase(&self, phase: super::acp_activity::Phase) {
        if let Some(activity) = self.activity.get().filter(|_| !self.started()) {
            activity.show(phase);
        }
    }

    pub fn clear_activity(&self) {
        if let Some(activity) = self.activity.get() {
            activity.clear();
        }
    }

    // A shared pool may reject several members in a row. Publish only the
    // transition to the member that produced the first upstream output.
    pub fn queue_notice(&self, notice: Option<String>) {
        *self.pending_notice.lock().unwrap_or_else(|e| e.into_inner()) = notice;
    }

    fn take_notice(&self) -> Option<String> {
        self.pending_notice.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    pub async fn finish_notice(&self) -> Result<(), ServiceError> {
        if let Some(text) = self.take_notice() { self.notice(text).await?; }
        Ok(())
    }

    // Local status is not upstream output. Publishing it must not commit an
    // attempt, disable pool failover or start the inference timing clock.
    pub async fn notice(&self, text: String) -> Result<(), ServiceError> {
        let events = notice_events(text);
        self.sender.send(events).await.map_err(|_| {
            ServiceError::new(499, "client_disconnected", "Client disconnected during account switch")
        })
    }

    pub fn started(&self) -> bool {
        self.started.load(Ordering::Relaxed)
    }

    pub fn first_output(&self) -> Option<std::time::Instant> {
        self.first_output.get().copied()
    }

    pub async fn send(&self, events: Vec<Value>) -> Result<(), mpsc::error::SendError<Vec<Value>>> {
        self.clear_activity();
        if self.first_output.get().is_none() && events.iter().any(|event| {
            matches!(event["type"].as_str(), Some("response.output_text.delta" | "response.reasoning_summary_text.delta"))
                && event["delta"].as_str().is_some_and(|text| !text.is_empty())
        }) {
            self.first_output.get_or_init(std::time::Instant::now);
        }
        if let Some(text) = self.take_notice() {
            self.sender.send(notice_events(text)).await?;
        }
        self.started.store(true, Ordering::Relaxed);
        self.sender.send(events).await
    }
}

struct StreamState {
    response_id: String,
    sequence: usize,
    closed_items: usize,
    notices: Vec<Value>,
}

impl StreamState {
    fn encode(&mut self, events: Vec<Value>) -> Bytes {
        let mut bytes = String::new();
        for mut event in events {
            if let Some(i) = event["output_index"].as_u64() {
                event["output_index"] = json!(i + self.notices.len() as u64);
            }
            if event["type"] == "response.output_item.done" {
                if protocol::switch_notice(&event["item"]) {
                    self.notices.push(event["item"].clone());
                } else {
                    self.closed_items += 1;
                }
            }
            if event["type"] == "response.completed" && !self.notices.is_empty() {
                if let Some(items) = event["response"]["output"].as_array_mut() {
                    items.splice(..0, self.notices.iter().cloned());
                }
            }
            event["sequence_number"] = json!(self.sequence);
            self.sequence += 1;
            bytes.push_str("data: ");
            bytes.push_str(&event.to_string());
            bytes.push_str("\n\n");
        }
        Bytes::from(bytes)
    }

    async fn finish(
        &self,
        result: Result<Response, ServiceError>,
    ) -> Result<Vec<Value>, ServiceError> {
        let invalid =
            || ServiceError::new(502, "acp_stream_invalid", "Invalid ACP terminal response");
        let bytes = to_bytes(result?.into_body(), protocol::MAX_RESPONSE_EVENTS_BYTES)
            .await
            .map_err(|_| invalid())?;
        let mut output = Vec::new();
        for line in std::str::from_utf8(&bytes)
            .map_err(|_| invalid())?
            .lines()
            .filter_map(|line| line.strip_prefix("data: "))
        {
            let event: Value = serde_json::from_str(line).map_err(|_| invalid())?;
            if event["type"] == "response.created" {
                if event["response"]["id"] != self.response_id {
                    return Err(invalid());
                }
                continue;
            }
            if event["output_index"]
                .as_u64()
                .is_some_and(|index| index < self.closed_items as u64)
            {
                continue;
            }
            output.push(event);
        }
        if output
            .last()
            .is_none_or(|event| event["type"] != "response.completed")
        {
            return Err(invalid());
        }
        Ok(output)
    }
}

pub(super) async fn run<F, Fut>(model: String, delegate: F) -> Result<Response, ServiceError>
where
    F: FnOnce(Progress) -> Fut,
    Fut: Future<Output = Result<Response, ServiceError>> + Send + 'static,
{
    let (sender, mut chunks) = mpsc::channel(8);
    let response_id = format!("resp_wb_{}", uuid::Uuid::new_v4().simple());
    let mut delegate = Box::pin(delegate(Progress {
        activity: Default::default(),
        pending_notice: Default::default(),
        response_id: response_id.clone(),
        sender,
        started: AtomicBool::new(false),
        first_output: Default::default(),
    }));
    // A fast delegate can queue the notice and complete in a single poll.
    // Drain that first batch just like the final batches below.
    use futures_util::future::Either;
    let (first, delegate) = tokio::select! {
        biased;
        first = chunks.recv() => (first, Either::Left(delegate)),
        result = &mut delegate => match chunks.try_recv() {
            Ok(first) => (Some(first), Either::Right(std::future::ready(result))),
            Err(_) => return result,
        },
    };
    let Some(first) = first else {
        return delegate.await;
    };
    let mut created = protocol::response_document(&response_id, &model, vec![]);
    created["status"] = json!("in_progress");
    let mut wire = StreamState {
        response_id,
        sequence: 0,
        closed_items: 0,
        notices: vec![],
    };
    let mut events = vec![json!({"type":"response.created","response":created})];
    events.extend(first);
    let opening = wire.encode(events);
    let body = stream::unfold(
        Some((Some(opening), delegate, chunks, wire)),
        |state| async {
            let (opening, mut delegate, mut chunks, mut wire) = state?;
            if let Some(opening) = opening {
                return Some((
                    Ok::<_, Infallible>(opening),
                    Some((None, delegate, chunks, wire)),
                ));
            }
            let result = tokio::select! {
                biased;
                next = chunks.recv() => match next {
                    Some(batch) => {
                        return Some((Ok(wire.encode(batch)), Some((None, delegate, chunks, wire))));
                    }
                    None => delegate.await,
                },
                result = &mut delegate => result,
            };
            // The same poll can publish the last batch and complete the future.
            let mut bytes = Vec::new();
            while let Ok(batch) = chunks.try_recv() {
                bytes.extend_from_slice(&wire.encode(batch));
            }
            let tail = match wire.finish(result).await {
                Ok(events) => events,
                // Once HTTP headers have been sent, give Codex the actual
                // terminal reason instead of a generic disconnected stream.
                Err(error)
                    if (error.status < 500 && error.code != "workbuddy_conversation_expired")
                        || super::workbuddy_delegate_runtime::is_terminal_failure(error.code) =>
                {
                    let mut event =
                        super::output_error::responses_event(&error, true, wire.sequence as u64);
                    event["response"]["id"] = json!(wire.response_id);
                    vec![event]
                }
                Err(error) => vec![
                    json!({"type":"error","code":error.code,"message":error.message,"status":error.status}),
                ],
            };
            bytes.extend_from_slice(&wire.encode(tail));
            Some((Ok(Bytes::from(bytes)), None))
        },
    );
    let headers = HeaderMap::from_iter([
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/event-stream"),
        ),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
    ]);
    Ok(downstream_response(
        StatusCode::OK,
        &headers,
        Body::from_stream(body),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workbuddy_compaction_never_becomes_progress_or_an_answer() {
        let mut display = Display::default();
        for event in ["agent_message_chunk", "agent_message"] {
            for text in ["<conversation_history_summary>", "private summary"] {
                let update = json!({
                    "sessionUpdate": event,
                    "_meta": {"codebuddy.ai/isCompactInternal": true},
                    "content": {"text": text}
                });
                assert_eq!(display.append_update(&update, false), None);
                assert!(!display.has_answer());
                assert!(display.flush(false).events.is_empty());
            }
            display.before_tools();
            assert!(display.flush(true).events.is_empty());
            assert!(display.take_items().is_empty());
        }
        let answer = json!({"sessionUpdate":"agent_message_chunk","content":{"text":"ready"}});
        assert_eq!(display.append_update(&answer, false), Some(5));
        assert_eq!(display.flush(true).events[2]["delta"], "ready");
        let items = display.take_items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["phase"], "final_answer");
    }

    #[test]
    fn workbuddy_compaction_does_not_change_visible_text_on_interruption() {
        let mut display = Display::default();
        let mut update = json!({"sessionUpdate":"agent_message_chunk","content":{"text":"start"}});
        display.append_update(&update, false).unwrap();
        assert_eq!(display.flush(false).events[2]["delta"], "start");
        update["_meta"] = json!({"codebuddy.ai/isCompactInternal":true});
        update["content"]["text"] = json!("private");
        assert_eq!(display.append_update(&update, false), None);
        assert_eq!(
            display.flush(true).events.last().unwrap()["item"]["content"][0]["text"],
            "start"
        );
        assert_eq!(display.take_items()[0]["content"][0]["text"], "start");
    }

    #[test]
    fn only_workbuddy_assistant_messages_with_a_boolean_marker_are_hidden() {
        let text = "<conversation_history_summary>";
        for (antigravity, meta) in [
            (false, json!({})),
            (false, json!({"codebuddy.ai/isCompactInternal":false})),
            (false, json!({"codebuddy.ai/isCompactInternal":"true"})),
            (true, json!({"codebuddy.ai/isCompactInternal":true})),
        ] {
            let mut display = Display::default();
            let update =
                json!({"sessionUpdate":"agent_message","content":{"text":text},"_meta":meta});
            assert_eq!(
                display.append_update(&update, antigravity),
                Some(text.len())
            );
            assert_eq!(display.take_items()[0]["content"][0]["text"], text);
        }
    }

    #[test]
    fn acp_first_chunk_is_immediate_and_closing_flushes_the_tail() {
        let mut display = Display::default();
        for (i, text) in ["第一", "段", "文字"].iter().enumerate() {
            display.append(&json!({"sessionUpdate":"agent_message_chunk","content":{"text":text}}));
            let batch = display.flush(false);
            if i == 0 {
                assert_eq!(batch.events[2]["delta"], "第一");
                let wait = display.segments[0]
                    .flush_at
                    .unwrap()
                    .saturating_duration_since(Instant::now());
                assert!(wait <= Duration::from_millis(50));
            } else {
                assert!(batch.events.is_empty());
                assert!(batch.deadline.is_some());
            }
        }
        display
            .append(&json!({"sessionUpdate":"agent_thought_chunk","content":{"text":"progress"}}));
        let batch = display.flush(true);
        assert_eq!(batch.events[0]["delta"], "段文字");
        assert_eq!(batch.events[3]["type"], "response.output_item.done");
        assert_eq!(batch.events[4]["type"], "response.output_item.added");
        assert_eq!(
            batch.events[6]["type"],
            "response.reasoning_summary_text.delta"
        );
        assert_eq!(
            batch.events.last().unwrap()["item"]["summary"][0]["text"],
            "progress"
        );
        assert!(display.flush(true).events.is_empty());
    }
}

#[cfg(test)]
mod phase_tests {
    use super::*;

    #[tokio::test]
    async fn antigravity_timing_starts_at_the_first_nonempty_output() {
        let (sender, _receiver) = mpsc::channel(4);
        let progress = Progress {
            activity: Default::default(),
            pending_notice: Default::default(),
            response_id: "test".into(), sender, started: AtomicBool::new(false),
            first_output: Default::default(),
        };
        progress.notice("switch".into()).await.unwrap();
        assert!(!progress.started() && progress.first_output().is_none());
        progress.send(vec![json!({"type":"response.output_item.added"}),
            json!({"type":"response.output_text.delta","delta":""})]).await.unwrap();
        assert!(progress.started());
        assert!(progress.first_output().is_none());
        progress.send(vec![json!({"type":"response.reasoning_summary_text.delta","delta":"a"})]).await.unwrap();
        let first = progress.first_output().unwrap();
        progress.send(vec![json!({"type":"response.output_text.delta","delta":"b"})]).await.unwrap();
        assert_eq!(progress.first_output(), Some(first));
    }

    #[test]
    fn acp_completion_is_one_commentary_then_the_actual_answer() {
        let marker = r#"::browser-complete{title="查看 WorkBuddy 账号积分"}"#;
        let answer = "已打开\n\n| 账号 | 积分 |\n|---|---|\n| 示例 | 6 |";
        let full = format!("{marker}\r\n\r\n{answer}");
        for boundary in full.char_indices().map(|(i, _)| i) {
            let mut display = Display::default();
            let mut emitted = vec![];
            for part in [&full[..boundary], &full[boundary..]] {
                display.append(
                    &json!({"sessionUpdate":"agent_message_chunk","content":{"text":part}}),
                );
                emitted.extend(display.flush(false).events);
            }
            display.append(&json!({"sessionUpdate":"agent_message","content":{"text":full}}));
            emitted.extend(display.flush(true).events);
            let out = display.take_items();
            assert_eq!(out.len(), 2, "boundary {boundary}");
            assert_eq!(out[0]["phase"], "commentary");
            assert_eq!(out[0]["content"][0]["text"], marker);
            assert_eq!(out[1]["phase"], "final_answer");
            assert_eq!(out[1]["content"][0]["text"], answer);
            for (i, item) in out.iter().enumerate() {
                let deltas = emitted
                    .iter()
                    .filter(|e| e["output_index"] == i && e["type"] == "response.output_text.delta")
                    .filter_map(|e| e["delta"].as_str())
                    .collect::<String>();
                assert_eq!(deltas, item["content"][0]["text"]);
                assert!(emitted
                    .iter()
                    .any(|e| e["type"] == "response.output_item.done" && e["item"] == *item));
            }
        }
    }

    #[test]
    fn acp_corrected_snapshot_keeps_the_sent_prefix_and_explicit_phase() {
        let mut display = Display::default();
        display.append(&json!({"sessionUpdate":"agent_message_chunk","content":{"text":"准备"}}));
        let first = display.flush(false);
        assert_eq!(first.events[2]["delta"], "准备");
        display
            .append(&json!({"sessionUpdate":"agent_message_chunk","content":{"text":"旧的尾部"}}));
        display.append(&json!({"sessionUpdate":"agent_message","phase":"partial_answer","content":{"text":"准备完成"}}));
        let end = display.flush(true);
        assert_eq!(end.events[0]["delta"], "完成");
        assert_eq!(
            end.events.last().unwrap()["item"]["phase"],
            "partial_answer"
        );
        assert_eq!(display.take_items()[0]["content"][0]["text"], "准备完成");
    }

    #[test]
    fn acp_keeps_quoted_markers_and_other_directives() {
        for text in [
            "```text\n::browser-complete{title=\"测试\"}\n```",
            "示例 `::browser-complete{title=\"读文件\"}`",
            "::code-comment{title=\"审查\"}",
            "::browser-complete{title=\"未结束",
            "::browser-complete{title=\"说明\"} 的意思",
        ] {
            let mut display = Display::default();
            display.append(&json!({"sessionUpdate":"agent_message_chunk","content":{"text":text}}));
            display.flush(true);
            let items = display.take_items();
            assert_eq!(items.len(), 1);
            assert_eq!(items[0]["content"][0]["text"], text);
            assert_eq!(items[0]["phase"], "final_answer");
        }
    }
}

#[cfg(test)]
mod switch_notice_tests {
    use super::*;

    #[tokio::test]
    async fn switch_notice_survives_immediate_completion() {
        let response = run("test".into(), |progress| async move {
            progress.queue_notice(Some("switched".into()));
            progress.finish_notice().await?;
            let doc = protocol::response_document(&progress.response_id, "test", vec![]);
            let end = json!({"type":"response.completed","response":doc});
            Ok(Response::new(Body::from(format!("data: {end}\n\n"))))
        }).await.unwrap();
        let bytes = to_bytes(response.into_body(), 16384).await.unwrap();
        let events: Vec<Value> = std::str::from_utf8(&bytes).unwrap().lines()
            .filter_map(|s| s.strip_prefix("data: "))
            .filter_map(|s| serde_json::from_str(s).ok()).collect();
        assert_eq!(events.iter().filter(|e| e["delta"] == "switched").count(), 1);
        assert_eq!(events.last().unwrap()["response"]["output"][0]["phase"], "commentary");
    }

    #[tokio::test]
    async fn switch_notice_only_announces_the_final_destination() {
        let (sender, mut chunks) = mpsc::channel(3);
        let progress = Progress {
            sender,
            response_id: "fixture".into(),
            activity: Default::default(),
            pending_notice: Default::default(),
            first_output: Default::default(),
            started: AtomicBool::new(false),
        };
        progress.queue_notice(Some("A to B".into()));
        progress.queue_notice(Some("A to C".into()));
        assert!(chunks.try_recv().is_err());
        assert!(!progress.started());
        progress
            .send(vec![
                json!({"type":"response.output_text.delta","delta":"answer"}),
            ])
            .await
            .unwrap();
        progress.finish_notice().await.unwrap();
        let notice = chunks.recv().await.unwrap();
        assert_eq!(notice[2]["delta"], "A to C");
        assert_eq!(chunks.recv().await.unwrap()[0]["delta"], "answer");
        assert!(chunks.try_recv().is_err());
    }

    #[test]
    fn switch_notice_is_not_sent_to_models_when_the_client_drops_item_ids() {
        let mut notice = notice_events("[Cockpit] switched\n\n`private@example.invalid`".into())
            .pop()
            .unwrap()["item"]
            .take();
        notice.as_object_mut().unwrap().remove("id");
        let body = json!({"model":"gpt-6","input":[notice,
            {"role":"assistant","phase":"commentary","content":"actual progress"},
            {"role":"user","content":"[Cockpit] user text"}]});
        let clean = super::super::request_compat::ingress(body).unwrap();
        assert_eq!(clean["input"].as_array().unwrap().len(), 2);
        assert!(!clean.to_string().contains("private@example.invalid"));
    }
}
