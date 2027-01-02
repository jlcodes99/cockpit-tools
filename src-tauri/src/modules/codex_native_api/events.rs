//! Bounded Responses SSE framing, inspection and compatibility repair.
use axum::body::Bytes;
use serde_json::Value;

use super::contract::ServiceError;
#[path = "sse_tail.rs"]
mod tail;

#[derive(Debug)]
pub(super) struct SseFrame {
    pub value: Option<Value>,
    /// Preserve the upstream terminal as history evidence when public output is repaired.
    /// This metadata is never serialized onto the client wire.
    pub identity_event: Option<Value>,
    pub bytes: Bytes,
}

pub(super) struct SseDecoder {
    pending: Vec<u8>,
    limit: usize,
    scan_from: usize,
    data_lines: IndependentDataLines,
    tail: tail::Tail,
    output: Option<super::output_items::OutputCollector>,
    terminal: bool,
    raw_json_tail: bool,
    pub done: bool,
}

impl SseDecoder {
    pub(super) fn new(limit: usize) -> Self {
        Self {
            pending: Vec::new(),
            limit,
            scan_from: 0,
            data_lines: IndependentDataLines::default(),
            tail: tail::Tail::default(),
            output: Some(super::output_items::OutputCollector::new()),
            terminal: false,
            raw_json_tail: false,
            done: false,
        }
    }

    /// The WebSocket bridge restores output after framing, where it can retain
    /// the original terminal's eligibility for automatic history rebuilding.
    pub(super) fn without_output_repair(limit: usize) -> Self {
        Self {
            output: None,
            ..Self::new(limit)
        }
    }

    /// A transport retry cannot discard an incomplete semantic frame or an
    /// unfinished missing-delimiter JSON compatibility tail.
    pub(super) fn at_frame_boundary(&self) -> bool {
        self.pending.is_empty() && !self.raw_json_tail && !self.terminal && !self.done
    }

    pub(super) fn push(&mut self, bytes: &[u8]) -> Result<Vec<Value>, ServiceError> {
        Ok(self
            .push_frames(bytes)?
            .into_iter()
            .filter_map(|frame| frame.value)
            .collect())
    }

    pub(super) fn finish(&mut self) -> Result<Vec<Value>, ServiceError> {
        Ok(self
            .finish_frames()?
            .into_iter()
            .filter_map(|frame| frame.value)
            .collect())
    }

    /// Keep complete frames from this transport chunk even if a later frame
    /// fails validation. Emit the bounded protocol failure immediately after
    /// them, rather than discarding data or waiting for another network chunk.
    pub(super) fn push_frames(&mut self, bytes: &[u8]) -> Result<Vec<SseFrame>, ServiceError> {
        if self.terminal || self.done {
            return Ok(Vec::new());
        }
        let mut frames = Vec::new();
        if let Err(error) = self.push_frames_inner(bytes, &mut frames) {
            if !frames.iter().any(|frame| frame.value.is_some()) {
                return Err(error);
            }
            let mut event = super::output_error::responses_event(&error, false, 0);
            event.as_object_mut().unwrap().remove("sequence_number");
            let bytes = super::output_error::event_sse(&event);
            frames.push(SseFrame {
                value: Some(event),
                identity_event: None,
                bytes,
            });
            self.pending.clear();
            self.tail = tail::Tail::default();
            self.scan_from = 0;
            self.data_lines = IndependentDataLines::default();
            self.terminal = true;
        }
        Ok(frames)
    }

    /// Complete JSON plus an explicit event field can be framed immediately.
    /// Data-only tail frames wait for the next field boundary or a clean EOF.
    fn push_frames_inner(
        &mut self,
        mut bytes: &[u8],
        frames: &mut Vec<SseFrame>,
    ) -> Result<(), ServiceError> {
        // A peer can omit both an SSE separator and the next data prefix.
        // This is accepted only immediately after a complete event object.
        if self.raw_json_tail && self.pending.iter().all(u8::is_ascii_whitespace)
            && trim_ascii(bytes).starts_with(b"{") {
            self.pending.splice(..0, b"data: ".iter().copied());
            self.tail = tail::Tail::default();
            self.raw_json_tail = false;
        } else if !bytes.iter().all(u8::is_ascii_whitespace) {
            self.raw_json_tail = false;
        }
        if !self.pending.is_empty() && starts_field(bytes) {
            let fields = fields(&self.pending);
            // Preserve the old missing-field-newline compatibility for two
            // complete data-only chunks. Actual newline-delimited data uses
            // the incremental scanner below, independent of TCP boundaries.
            if !self.pending.contains(&b'\n')
                && fields.event.is_none()
                && self.pending.len() <= self.limit
                && bytes.len() <= self.limit
                && data_object(&self.pending)
                && !bytes.contains(&b'\n')
                && data_object(bytes)
            {
                let pending = std::mem::take(&mut self.pending);
                self.tail = tail::Tail::default();
                self.append_frames(&pending, b"\n\n", &mut *frames)?;
                self.scan_from = 0;
                self.data_lines = IndependentDataLines::default();
            } else if !self.pending.ends_with(b"\n")
                && !self.pending.ends_with(b"\r")
                && !bytes.starts_with(b"\n")
                && !bytes.starts_with(b"\r")
                && (self
                    .pending
                    .rsplit(|byte| *byte == b'\n')
                    .next()
                    .is_some_and(data_object)
                    || (fields.data.is_empty()
                        && complete_event_field(&self.pending)
                        && trim_ascii(bytes).starts_with(b"data:")))
            {
                self.pending.push(b'\n');
            }
        }
        while !bytes.is_empty() && !self.terminal && !self.done {
            // A chunk may contain many small events. Bound the pending frame,
            // rather than reject a large transport chunk containing valid frames.
            let remaining = self
                .pending_limit()
                .saturating_add(4)
                .saturating_sub(self.pending.len());
            if remaining == 0 {
                return Err(event_too_large());
            }
            let count = remaining.min(bytes.len());
            self.pending.extend_from_slice(&bytes[..count]);
            bytes = &bytes[count..];
            let mut consumed = 0;
            loop {
                let standard = frame_end(&self.pending[self.scan_from..])
                    .map(|(offset, separator)| (self.scan_from + offset, separator, false));
                let separate = self
                    .data_lines
                    .boundary(&self.pending[consumed..], false)
                    .map(|(offset, separator)| (consumed + offset, separator, true));
                let Some((end, separator, repaired)) = [standard, separate]
                    .into_iter()
                    .flatten()
                    .min_by_key(|(end, _, _)| *end)
                else {
                    break;
                };
                self.check_line_size(&self.pending[consumed..end])?;
                let raw = self.pending[consumed..end].to_vec();
                let delimiter = if repaired {
                    b"\n\n".to_vec()
                } else {
                    self.pending[end..end + separator].to_vec()
                };
                self.append_frames(&raw, &delimiter, &mut *frames)?;
                consumed = end + separator;
                self.data_lines = IndependentDataLines::default();
                self.scan_from = consumed;
                if self.terminal || self.done {
                    break;
                }
            }
            self.pending.drain(..consumed);
            if consumed != 0 {
                self.tail = tail::Tail::default();
            }
            self.scan_from = self.pending.len().saturating_sub(3);
            if self.terminal || self.done {
                self.pending.clear();
                self.tail = tail::Tail::default();
                self.data_lines = IndependentDataLines::default();
                self.scan_from = 0;
                break;
            }
            if self.pending.len() > self.pending_limit() {
                return Err(event_too_large());
            }
        }
        if self.tail.complete(&self.pending) {
            let fields = fields(&self.pending);
            if fields.event.is_some() && fields.valid_data() {
                let pending = std::mem::take(&mut self.pending);
                self.tail = tail::Tail::default();
                self.append_frames(&pending, b"\n\n", &mut *frames)?;
                self.scan_from = 0;
                self.data_lines = IndependentDataLines::default();
                self.raw_json_tail = true;
            }
        }
        Ok(())
    }

    pub(super) fn finish_frames(&mut self) -> Result<Vec<SseFrame>, ServiceError> {
        if self.terminal || self.done || !self.has_partial_event() {
            self.pending.clear();
            self.tail = tail::Tail::default();
            self.data_lines = IndependentDataLines::default();
            self.scan_from = 0;
            return Ok(Vec::new());
        }
        let mut frames = Vec::new();
        while let Some((end, separator)) = self.data_lines.boundary(&self.pending, true) {
            self.check_line_size(&self.pending[..end])?;
            let raw = self.pending[..end].to_vec();
            self.append_frames(&raw, b"\n\n", &mut frames)?;
            self.pending.drain(..end + separator);
            self.tail = tail::Tail::default();
            self.data_lines = IndependentDataLines::default();
            self.scan_from = 0;
            if self.terminal || self.done {
                self.pending.clear();
                self.tail = tail::Tail::default();
                return Ok(frames);
            }
        }
        let fields = fields(&self.pending);
        if !fields.data.is_empty() && !fields.valid_data() {
            return Err(ServiceError::new(
                502,
                "incomplete_upstream_stream",
                "Upstream stream ended within an event",
            ));
        }
        let pending = std::mem::take(&mut self.pending);
        self.tail = tail::Tail::default();
        self.scan_from = 0;
        self.data_lines = IndependentDataLines::default();
        self.append_frames(&pending, b"\n\n", &mut frames)?;
        Ok(frames)
    }

    fn pending_limit(&self) -> usize {
        // Confirming independent lines needs at most one following bounded
        // frame, not an unbounded aggregate or a larger individual event.
        let prefix = self
            .data_lines
            .first
            .filter(|(end, _)| *end <= self.limit)
            .map_or(0, |(end, separator)| end.saturating_add(separator));
        // Go's Scanner limits the data line; a preceding event field does not
        // consume that line's budget. Retain a finite pending buffer as well.
        let mut remaining = self.pending.as_slice();
        let mut metadata = 0;
        while !remaining.starts_with(b"data:") {
            let Some(end) = remaining.iter().position(|byte| *byte == b'\n') else {
                metadata = 0;
                break;
            };
            metadata += end + 1;
            remaining = &remaining[end + 1..];
        }
        let metadata = if metadata < self.pending.len() { metadata } else { 0 };
        self.limit.saturating_add(prefix).saturating_add(metadata)
    }

    fn check_line_size(&self, bytes: &[u8]) -> Result<(), ServiceError> {
        if bytes.split(|byte| *byte == b'\n').any(|line| line.len() >= self.limit) {
            return Err(event_too_large());
        }
        Ok(())
    }

    pub(super) fn has_partial_event(&self) -> bool {
        self.pending.iter().any(|byte| !byte.is_ascii_whitespace())
    }

    fn append_frames(&mut self, raw: &[u8], separator: &[u8], frames: &mut Vec<SseFrame>) -> Result<(), ServiceError> {
        match self.decode_frame(raw, separator) {
            Ok(frame) => { frames.push(frame); Ok(()) },
            Err(error) => {
                let fields = fields(raw);
                let Some(parts) = super::event_documents::split(&fields.data) else { return Err(error); };
                for (index, part) in parts.into_iter().enumerate() {
                    if self.terminal || self.done { break; }
                    let mut frame = Vec::new();
                    // Preserve comments and IDs on the first recovered event.
                    if index == 0 {
                        for line in raw.split(|b| *b == b'\n') {
                            if !line.starts_with(b"data:") && !line.starts_with(b"event:") && !line.is_empty() {
                                frame.extend_from_slice(line); frame.push(b'\n');
                            }
                        }
                    }
                    frame.extend_from_slice(b"data: "); frame.extend_from_slice(part);
                    frames.push(self.decode_frame(&frame, b"\n\n")?);
                }
                Ok(())
            }
        }
    }

    fn decode_frame(&mut self, raw: &[u8], separator: &[u8]) -> Result<SseFrame, ServiceError> {
        let fields = fields(raw);
        let mut wire = Vec::with_capacity(raw.len() + separator.len());
        wire.extend_from_slice(raw);
        wire.extend_from_slice(separator);
        if fields.data.is_empty() {
            return Ok(SseFrame {
                value: None,
                identity_event: None,
                bytes: wire.into(),
            });
        }
        if fields.data == b"[DONE]" {
            self.done = true;
            return Ok(SseFrame {
                value: None,
                identity_event: None,
                bytes: wire.into(),
            });
        }
        let mut value: Value = serde_json::from_slice(&fields.data).map_err(|_| {
            ServiceError::new(
                502,
                "invalid_upstream_event",
                "Upstream returned an invalid Responses event",
            )
        })?;
        let mut changed = false;
        let mut preserve_failure_wire = false;
        let terminal = terminal_kind_for_event(&value, fields.event.as_deref());
        let declared_metadata = terminal.is_none()
            && super::upstream_errors::has_error_payload(&value, None);
        let flat_error = super::upstream_errors::flat_error_details(&value);
        if let Some(object) = value.as_object_mut() {
            let kind = object
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let declared_failure = fields.event.as_deref().is_some_and(failure_kind);
            let payload_failure = terminal.is_some_and(failure_kind);
            if payload_failure || declared_failure {
                let failure = if failure_kind(&kind) {
                    kind.to_owned()
                } else if declared_failure {
                    fields.event.clone().unwrap()
                } else {
                    terminal.unwrap_or("error").into()
                };
                let failure = if failure == "response.error" {
                    "error".into()
                } else {
                    failure
                };
                if kind != failure {
                    // `type` may be an upstream error classification rather
                    // than the SSE event kind. Preserve it before normalization.
                    if declared_failure && !kind.is_empty() && !failure_kind(&kind) {
                        preserve_failure_wire = true;
                        let nested = object.get("error").is_some_and(super::upstream_errors::error_value)
                            || object
                                .get("response")
                                .and_then(|response| response.get("error"))
                                .is_some_and(super::upstream_errors::error_value)
                            || object
                                .get("body")
                                .and_then(|body| body.get("error"))
                                .is_some_and(super::upstream_errors::error_value);
                        if nested {
                            object
                                .insert("original_error_type".into(), Value::String(kind.clone()));
                        } else {
                            object.insert("error".into(), flat_error.clone());
                        }
                    }
                    object.insert("type".into(), Value::String(failure));
                    changed = true;
                }
            } else if kind.is_empty() || declared_metadata {
                if let Some(event) = fields.event.as_ref().filter(|event| !event.is_empty()) {
                    object.insert("type".into(), Value::String(event.clone()));
                    changed = true;
                }
            }
        }
        let normalized_error = super::upstream_errors::normalize_response_error(&mut value);
        changed |= normalized_error;
        let identity_restored = self
            .output
            .as_ref()
            .is_some_and(|output| output.can_restore_identity(&value));
        let original = (self.output.is_some()
            && matches!(
                value["type"].as_str(),
                Some("response.completed" | "response.done" | "response.incomplete")
            ))
        .then(|| value.clone());
        let repaired_output = self
            .output
            .as_mut()
            .map(|output| output.observe(&mut value))
            .transpose()?
            .unwrap_or(false);
        changed |= repaired_output;
        if value.get("response").is_some()
            || value["type"]
                .as_str()
                .is_some_and(|kind| kind.starts_with("response."))
            || value["object"].as_str() == Some("response")
        {
            changed |= super::output_usage::normalize_usage_details(&mut value);
        }
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        if kind == "response.completed" && !completed_response(&value) {
            return Err(ServiceError::new(
                502,
                "invalid_upstream_event",
                "Completed response requires a completed status and a nonempty response ID",
            ));
        }
        self.terminal = response_terminal_kind(&value).is_some();
        if changed && (!preserve_failure_wire || repaired_output || normalized_error) {
            wire.clear();
            for line in raw.split(|byte| *byte == b'\n') {
                let line = line.strip_suffix(b"\r").unwrap_or(line);
                let trimmed = trim_ascii(line);
                if trimmed.is_empty() || trimmed.starts_with(b"data:") {
                    continue;
                }
                if trimmed.starts_with(b"event:") && !kind.is_empty() {
                    wire.extend_from_slice(b"event: ");
                    wire.extend_from_slice(kind.as_bytes());
                } else {
                    wire.extend_from_slice(line);
                }
                wire.push(b'\n');
            }
            wire.extend_from_slice(b"data: ");
            let mut wire_value = value.clone();
            if let Some(object) = wire_value.as_object_mut() {
                object.remove("original_error_type");
            }
            wire.extend_from_slice(wire_value.to_string().as_bytes());
            wire.extend_from_slice(b"\n\n");
        }
        // Go bounds upstream lines, not a terminal rebuilt from prior output items.
        if !repaired_output { self.check_line_size(&wire)?; }
        Ok(SseFrame {
            value: Some(value),
            identity_event: original.filter(|_| repaired_output && !identity_restored),
            bytes: wire.into(),
        })
    }
}

struct Fields {
    data: Vec<u8>,
    event: Option<String>,
}
impl Fields {
    fn valid_data(&self) -> bool {
        !self.data.is_empty()
            && (self.data == b"[DONE]" || serde_json::from_slice::<Value>(&self.data).is_ok() || super::event_documents::split(&self.data).is_some())
    }
}
fn fields(raw: &[u8]) -> Fields {
    let mut result = Fields {
        data: Vec::new(),
        event: None,
    };
    let mut found = false;
    for line in raw.split(|byte| *byte == b'\n') {
        let line = trim_ascii(line);
        if let Some(data) = line.strip_prefix(b"data:") {
            if found {
                result.data.push(b'\n');
            }
            result
                .data
                .extend_from_slice(data.strip_prefix(b" ").unwrap_or(data));
            found = true;
        } else if let Some(event) = line.strip_prefix(b"event:") {
            result.event = std::str::from_utf8(trim_ascii(event))
                .ok()
                .map(str::to_owned);
        }
    }
    result
}
fn trim_ascii(mut value: &[u8]) -> &[u8] {
    while value.first().is_some_and(u8::is_ascii_whitespace) {
        value = &value[1..];
    }
    while value.last().is_some_and(u8::is_ascii_whitespace) {
        value = &value[..value.len() - 1];
    }
    value
}
fn starts_field(bytes: &[u8]) -> bool {
    let bytes = trim_ascii(bytes);
    [b"data:".as_slice(), b"event:", b"id:", b"retry:", b":"]
        .into_iter()
        .any(|prefix| bytes.starts_with(prefix))
}

fn complete_event_field(raw: &[u8]) -> bool {
    raw.rsplit(|byte| *byte == b'\n')
        .next()
        .map(trim_ascii)
        .and_then(|line| line.strip_prefix(b"event:"))
        .map(trim_ascii)
        .is_some_and(|kind| {
            !kind.is_empty()
                && std::str::from_utf8(kind).is_ok()
                && !kind.iter().any(|byte| byte.is_ascii_whitespace())
        })
}

/// Some Responses peers omit the blank separator between data-only JSON
/// events. Repair complete object lines or an existing following [DONE]; an incomplete
/// JSON line still belongs to the ordinary multiline SSE field. Event/id/retry
/// and comment fields are handled exclusively by standard SSE framing.
#[derive(Default)]
struct IndependentDataLines {
    scan_from: usize,
    line_start: usize,
    first: Option<(usize, usize)>,
    disabled: bool,
}

fn data_object(line: &[u8]) -> bool {
    trim_ascii(line)
        .strip_prefix(b"data:")
        .and_then(|data| serde_json::from_slice::<Value>(trim_ascii(data)).ok())
        .is_some_and(|value| value.is_object())
}

fn data_done(line: &[u8]) -> bool {
    trim_ascii(line)
        .strip_prefix(b"data:")
        .is_some_and(|data| trim_ascii(data) == b"[DONE]")
}

impl IndependentDataLines {
    fn boundary(&mut self, raw: &[u8], eof: bool) -> Option<(usize, usize)> {
        if self.disabled {
            return None;
        }
        while self.scan_from < raw.len() {
            let offset = raw[self.scan_from..].iter().position(|byte| *byte == b'\n');
            let scanned = offset.map_or(raw.len() - self.scan_from, |offset| offset + 1);
            self.scan_from += scanned;
            let Some(_) = offset else {
                break;
            };
            let newline = self.scan_from - 1;
            let line = &raw[self.line_start..newline];
            if !data_object(line) && !(self.first.is_some() && data_done(line)) {
                self.disabled = true;
                return None;
            }
            if let Some(first) = self.first {
                return Some(first);
            }
            self.first = Some(if newline > 0 && raw[newline - 1] == b'\r' {
                (newline - 1, 2)
            } else {
                (newline, 1)
            });
            self.line_start = self.scan_from;
        }
        if eof && self.first.is_some() && self.line_start < raw.len() {
            if data_object(&raw[self.line_start..]) || data_done(&raw[self.line_start..]) {
                return self.first;
            }
            self.disabled = true;
        }
        None
    }
}
/// Shared terminal classification for SSE, WebSocket and identity observation.
/// A failure status is authoritative even when an upstream uses a generic or
/// stale event type. A created event is never a successful checkpoint.
pub(super) fn response_terminal_kind(event: &Value) -> Option<&'static str> {
    terminal_kind_for_event(event, None)
}

fn terminal_kind_for_event(event: &Value, declared_event: Option<&str>) -> Option<&'static str> {
    let kind = event
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let response = event.get("response").unwrap_or(event);
    if super::upstream_errors::has_error_payload(event, declared_event) {
        return Some("error");
    }
    match response.get("status").and_then(Value::as_str) {
        Some("failed") => return Some("response.failed"),
        Some("incomplete") => return Some("response.incomplete"),
        Some("cancelled") => return Some("response.cancelled"),
        _ => {}
    }
    match kind {
        "error" | "response.error" => Some("error"),
        "response.failed" => Some("response.failed"),
        "response.incomplete" => Some("response.incomplete"),
        "response.cancelled" => Some("response.cancelled"),
        "response.completed" => Some("response.completed"),
        "response.done" => Some("response.done"),
        "" | "response" if response.get("status").and_then(Value::as_str) == Some("completed") => {
            Some("response.completed")
        }
        _ => None,
    }
}

fn failure_kind(kind: &str) -> bool {
    matches!(
        kind,
        "response.failed"
            | "response.incomplete"
            | "response.cancelled"
            | "response.error"
            | "error"
    )
}
pub(super) fn completed_response(event: &Value) -> bool {
    let response = event.get("response").unwrap_or(event);
    response.get("status").and_then(Value::as_str) == Some("completed")
        && response
            .get("id")
            .and_then(Value::as_str)
            .is_some_and(|id| !id.trim().is_empty())
        && !event.get("error").is_some_and(|error| !error.is_null())
        && !response.get("error").is_some_and(|error| !error.is_null())
}

/// Upstreams occasionally terminate a normally streaming response with a
/// `response.incomplete` event that explains itself neither semantically
/// (`incomplete_details` missing/null, or its reason null/"unknown") nor in
/// usage (`usage` missing or zero). Codex clients parse that terminal as a
/// non-retryable turn error (`Incomplete response returned, reason: unknown`)
/// and abort the turn instead of running their built-in stream reconnect.
pub(super) fn silent_incomplete_termination(event: &Value) -> bool {
    if response_terminal_kind(event) != Some("response.incomplete") {
        return false;
    }
    let response = event.get("response").unwrap_or(event);
    let reason = response
        .pointer("/incomplete_details/reason")
        .and_then(Value::as_str)
        .map(str::trim);
    let explained = reason.is_some_and(|reason| {
        !reason.is_empty() && !reason.eq_ignore_ascii_case("unknown")
    });
    if explained {
        return false;
    }
    if response.get("output").is_some_and(|v| !v.is_null() && !v.as_array().is_some_and(Vec::is_empty))
        || response["output_text"].as_str().is_some_and(|text| !text.is_empty())
    {
        return false;
    }
    let usage = &response["usage"];
    usage.is_null() || (usage.is_object() && [
        "/input_tokens", "/output_tokens", "/total_tokens", "/output_tokens_details/reasoning_tokens",
    ].iter().all(|path| usage.pointer(path).is_none_or(|v| v.as_u64() == Some(0))))

}

fn event_too_large() -> ServiceError {
    ServiceError::new(
        502,
        "upstream_event_too_large",
        "Upstream event exceeds the configured size limit",
    )
}
fn frame_end(bytes: &[u8]) -> Option<(usize, usize)> {
    for index in 0..bytes.len().saturating_sub(1) {
        if bytes[index..].starts_with(b"\n\n") {
            return Some((index, 2));
        }
        if bytes[index..].starts_with(b"\r\n\r\n") {
            return Some((index, 4));
        }
    }
    None
}

#[derive(Default)]
pub(super) struct ResponseObservation {
    pub(super) visible_product: bool,
    pub terminal: bool,
    pub succeeded: bool,
    pub usage: Option<Value>,
    pub response: Option<Value>,
    pub error: Option<String>,
    pub error_message: Option<String>,
    pub credential_scope: bool,
    pub request_scoped: bool,
    pub transient_rate_limit: bool,
    pub retry_after: Option<std::time::Duration>,
    pub http_status: Option<u16>,
    pub service_tier: Option<String>,
    pub observed_top_p: Option<f64>,
}

impl ResponseObservation {
    pub(super) fn observe(&mut self, event: &Value) {
        if self.terminal {
            return;
        }
        if let Some(top_p) = super::diagnostics::extract_observed_top_p(event) {
            self.observed_top_p = Some(top_p);
        }
        if let Some(usage) = event
            .pointer("/response/usage")
            .filter(|usage| !usage.is_null())
        {
            self.usage = Some(usage.clone());
        }
        if let Some(value) = retry_after_event(event) {
            self.retry_after = Some(self.retry_after.map_or(value, |current| current.max(value)));
        }
        let kind = event
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        self.transient_rate_limit |= super::transient_rate_limit::applies(event);
        let (message, credential_scope) = super::diagnostics::upstream_error_metadata(event);
        if message.is_some() {
            self.error_message = message;
        }
        self.credential_scope |= credential_scope;
        let error_code = super::diagnostics::error_object(event)
            .get("code")
            .and_then(Value::as_str);
        let model_unavailable = matches!(kind, "error" | "response.error" | "response.failed")
            && super::upstream_errors::model_unavailable(400, event, "");
        if model_unavailable {
            self.http_status = Some(404);
        }
        if let Some(code) = error_code {
            self.http_status = match code {
                "rate_limit_exceeded" | "insufficient_quota" | "usage_limit_reached" | "usage_limit_exceeded" => Some(429),
                "invalid_api_key"
                | "invalid_token"
                | "invalid_grant"
                | "reauthorization_required" => Some(401),
                "account_deactivated" | "account_suspended" => Some(403),
                _ => super::chatgpt_plan_wire::error_status(code).or(self.http_status),
            };
        }
        if let Some((status, _)) = super::bootstrap::rejection(event) {
            self.http_status = self.http_status.or(Some(status));
        }
        if let Some(status) = event
            .get("status")
            .and_then(Value::as_u64)
            .and_then(|status| u16::try_from(status).ok())
        {
            self.http_status = Some(status);
        }
        if let Some(status) =
            super::upstream_errors::chat_failure(event, self.http_status.unwrap_or(502))
                .map(|error| error.status)
        {
            self.http_status = Some(status);
            let (message, scope) =
                super::diagnostics::upstream_error_metadata_status(status, event);
            if message.is_some() {
                self.error_message = message;
            }
            self.credential_scope |= scope;
            self.request_scoped = super::upstream_errors::request_fault(status, event);
        }
        let terminal = response_terminal_kind(event);
        if terminal.is_some_and(|kind| kind != "error") {
            self.terminal = true;
            self.succeeded = terminal
                .is_some_and(|kind| matches!(kind, "response.completed" | "response.done"))
                && completed_response(event);
            let response = event.get("response").unwrap_or(event);
            // Created and in-progress events can echo a provisional tier.
            self.service_tier = response
                .get("service_tier")
                .and_then(Value::as_str)
                .filter(|tier| !tier.trim().is_empty())
                .map(str::to_owned);
            self.response = Some(response.clone());
            if !self.succeeded {
                self.error = Some(
                    if model_unavailable {
                        "upstream_model_unavailable"
                    } else {
                        error_code.unwrap_or(terminal.unwrap_or(kind))
                    }
                    .to_string(),
                );
            }
        } else if terminal == Some("error") {
            self.terminal = true;
            self.error = Some(
                if model_unavailable {
                    "upstream_model_unavailable"
                } else {
                    error_code.unwrap_or("upstream_error")
                }
                .to_string(),
            );
        }
    }
}

pub(super) fn retry_after_headers(headers: &axum::http::HeaderMap) -> Option<std::time::Duration> {
    headers
        .get(axum::http::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(parse_retry_after)
}

fn parse_retry_after(value: &str) -> Option<std::time::Duration> {
    let value = value.trim();
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(std::time::Duration::from_secs(seconds));
    }
    let deadline = chrono::DateTime::parse_from_rfc2822(value).ok()?;
    Some(
        (deadline.with_timezone(&chrono::Utc) - chrono::Utc::now())
            .to_std()
            .unwrap_or_default(),
    )
}

pub(super) fn retry_after_event(event: &Value) -> Option<std::time::Duration> {
    fn seconds(value: &Value) -> Option<std::time::Duration> {
        if let Some(seconds) = value.as_u64() {
            return Some(std::time::Duration::from_secs(seconds));
        }
        let seconds = value
            .as_f64()
            .or_else(|| value.as_str()?.trim().parse::<f64>().ok())?;
        std::time::Duration::try_from_secs_f64(seconds).ok()
    }
    let mut delay: Option<std::time::Duration> = None;
    let mut retain = |next: std::time::Duration| {
        delay = Some(delay.map_or(next, |current| current.max(next)));
    };
    let body = super::upstream_errors::can_infer_wrapped_error(event, None)
        .then(|| event.get("body")).flatten();
    for headers in [
        event.get("headers"),
        event.pointer("/error/headers"),
        event.pointer("/response/error/headers"),
        body.and_then(|body| body.pointer("/error/headers")),
        body.and_then(|body| body.get("headers")),
    ] {
        if let Some(headers) = headers.and_then(Value::as_object) {
            for (name, value) in headers {
                if name.eq_ignore_ascii_case("retry-after") {
                    let values = value.as_array().map_or_else(|| std::slice::from_ref(value), Vec::as_slice);
                    for value in values {
                        if let Some(next) = value.as_str().and_then(parse_retry_after).or_else(|| seconds(value)) {
                            retain(next);
                        }
                    }
                }
            }
        }
    }
    for error in [
        Some(event),
        Some(super::diagnostics::error_object(event)),
        event.get("error"),
        event.get("response"),
        event.pointer("/response/error"),
        body,
        body.and_then(|body| body.get("error")),
    ] {
        let Some(error) = error else {
            continue;
        };
        for key in ["retry_after", "retry_after_seconds"] {
            if let Some(next) = error.get(key).and_then(seconds) {
                retain(next);
            }
        }
        if let Some(seconds) = error.get("resets_in_seconds").and_then(Value::as_u64) {
            retain(std::time::Duration::from_secs(seconds));
        }
        if let Some(reset) = error.get("resets_at").and_then(Value::as_i64) {
            let seconds = reset.saturating_sub(chrono::Utc::now().timestamp()).max(0) as u64;
            retain(std::time::Duration::from_secs(seconds));
        }
    }
    delay
}
