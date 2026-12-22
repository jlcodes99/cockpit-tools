//! Independent Dubias decoder. Only a sealed number sequence can survive a broken stream.
use crate::modules::dubias_core::{minimum_numbers, parse_numbers, NumberCounter};
use regex::Regex;
use serde_json::Value;
use std::{
    sync::LazyLock,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Api {
    Responses,
    Chat,
    Anthropic,
}

#[derive(Default)]
pub(super) struct Reply {
    pub raw: String,
    pub accepted_text: String,
    pub count: usize,
    pub model: Option<String>,
    pub id: Option<String>,
    pub usage: Option<Value>,
    pub ttft: Option<u64>,
    pub speed: Option<f64>,
    pub estimated: bool,
    pub error: Option<String>,
    #[cfg(test)]
    first_byte_ms: Option<u64>,
    #[cfg(test)]
    truncated: bool,
}

fn estimate(text: &str) -> f64 {
    static PARTS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r" ?\p{L}+|\p{N}+|\s+|[^\s\p{L}\p{N}]+").unwrap());
    static LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{L}").unwrap());
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{N}").unwrap());
    PARTS
        .find_iter(text)
        .map(|m| {
            let s = m.as_str();
            if NUMBER.is_match(s) {
                s.encode_utf16().count().div_ceil(3)
            } else if LETTER.is_match(s) {
                s.encode_utf16().count().div_ceil(4)
            } else {
                1
            }
        })
        .sum::<usize>() as f64
}

#[derive(Default)]
struct Meter {
    first: f64,
    first_text: String,
    last: f64,
    events: usize,
    reasoning: Option<f64>,
}
impl Meter {
    fn update(&mut self, delta: &str, ms: f64) {
        if delta.is_empty() {
            return;
        }
        if self.events == 0 {
            self.first = ms;
            self.first_text = delta.into();
        }
        self.events += 1;
        self.last = ms;
    }
    fn finish(&self, out: &mut Reply) {
        if self.events == 0 {
            return;
        }
        out.ttft = Some(self.first.round() as u64);
        if self.events < 4 {
            return;
        }
        let total = estimate(&out.raw);
        if total == 0. {
            return;
        }
        let share = (total - estimate(&self.first_text)) / total;
        let mut window = self.last - self.first;
        let mut tokens = total * share;
        let mut estimated = true;
        let u = out.usage.as_ref().unwrap_or(&Value::Null);
        let output = u["completion_tokens"]
            .as_f64()
            .or_else(|| u["output_tokens"].as_f64());
        let reasoning = u["completion_tokens_details"]["reasoning_tokens"]
            .as_f64()
            .or_else(|| u["output_tokens_details"]["reasoning_tokens"].as_f64());
        if let Some(output) = output.filter(|n| *n > 0.) {
            if let Some(start) = self
                .reasoning
                .filter(|t| reasoning.is_none() && *t < self.first)
            {
                if output >= 0.5 * total {
                    tokens = output;
                    window = self.last - start;
                    estimated = false;
                }
            } else {
                let visible = output - reasoning.unwrap_or_default();
                if (0.5 * total..=2. * total).contains(&visible) {
                    tokens = visible * share;
                    estimated = false;
                }
            }
        }
        if window >= 250. && tokens >= 16. {
            out.speed = Some(tokens * 1000. / window);
            out.estimated = estimated;
        }
    }
}

fn output_text<'a>(items: impl Iterator<Item = &'a Value>) -> String {
    items
        .filter(|v| v["type"] == "message")
        .flat_map(|v| v["content"].as_array().into_iter().flatten())
        .filter(|v| v["type"] == "output_text")
        .filter_map(|v| v["text"].as_str())
        .collect()
}

const REFUSED: &str = "The model refused the request.";
fn detail(d: &Value) -> Option<&str> {
    [
        d["error"]["message"].as_str(),
        d["message"].as_str(),
        d["error"].as_str(),
        d["incomplete_details"]["reason"].as_str(),
    ]
    .into_iter()
    .flatten()
    .find(|s| !s.is_empty())
}
fn clean(message: &str, key: &str) -> String {
    let safe = if key.trim().is_empty() {
        message.to_owned()
    } else {
        message.replace(key.trim(), "[REDACTED]")
    };
    safe.chars().filter(|c| !c.is_control()).take(500).collect()
}

struct Decoder {
    api: Api,
    expected: Option<usize>,
    reply: Reply,
    meter: Meter,
    numbers: NumberCounter,
    finish: String,
    terminal: bool,
    sealed: Option<Instant>,
    sealed_len: usize,
}
fn sniff_sse(bytes: &[u8], eof: bool) -> Option<bool> {
    let trimmed = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let start = trimmed
        .iter()
        .position(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'));
    let Some(start) = start else {
        return eof.then_some(false);
    };
    let head = &trimmed[start..];
    const PREFIXES: &[&[u8]] = &[b"event:", b"data:", b":", b"id:", b"retry:"];
    if PREFIXES.iter().any(|p| head.starts_with(p)) {
        return Some(true);
    }
    if !eof && PREFIXES.iter().any(|p| p.starts_with(head)) {
        return None;
    }
    Some(false)
}

impl Decoder {
    fn new(api: Api, expected: Option<usize>) -> Self {
        Self {
            api,
            expected,
            reply: Reply::default(),
            meter: Meter::default(),
            numbers: Default::default(),
            finish: String::new(),
            terminal: false,
            sealed: None,
            sealed_len: 0,
        }
    }
    fn metadata(&mut self, d: &Value) {
        if let Some(m) = d["model"].as_str().filter(|v| !v.is_empty()) {
            self.reply.model = Some(m.into());
        }
        if let Some(id) = d["id"].as_str().filter(|v| !v.is_empty()) {
            self.reply.id = Some(id.into());
        }
        if let Some(fields) = d["usage"].as_object() {
            let usage = self
                .reply
                .usage
                .get_or_insert_with(|| serde_json::json!({}));
            for (k, v) in fields {
                if !v.is_null() || usage.get(k).is_none() {
                    usage[k] = v.clone();
                }
            }
        }
    }
    fn append(&mut self, s: &str, ms: f64) {
        let Some(expected) = self.expected else {
            return;
        };
        if s.is_empty() {
            return;
        }
        self.meter.update(s, ms);
        self.reply.raw.push_str(s);
        if self.sealed.is_some() {
            return;
        }
        self.reply.count = self.numbers.push(s).min(expected);
        if self.reply.count == expected {
            self.seal(expected);
            #[cfg(test)]
            {
                self.reply.truncated = true;
            }
        }
    }
    fn seal(&mut self, n: usize) {
        self.reply.accepted_text = parse_numbers(&self.reply.raw)
            .iter()
            .take(n)
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        self.sealed_len = self.reply.raw.len();
        self.sealed = Some(Instant::now());
    }
    fn check_finish(&self) -> Result<(), String> {
        if matches!(self.finish.as_str(), "refusal" | "content_filter") {
            return Err(REFUSED.into());
        }
        if !self.terminal || !matches!(self.finish.as_str(), "stop" | "completed" | "end_turn") {
            let why = if self.finish.is_empty() {
                "missing finish status"
            } else {
                &self.finish
            };
            return Err(format!("The response did not complete ({why})."));
        }
        Ok(())
    }
    fn event(&mut self, d: &Value, ms: f64, json: bool) -> Result<(), String> {
        let kind = d["type"].as_str().unwrap_or("");
        if !d["error"].is_null() || kind == "error" {
            return Err(format!(
                "Upstream error: {}",
                detail(d).unwrap_or("Request failed.")
            ));
        }
        self.metadata(d);
        self.terminal |= json;
        if json && self.expected.is_some() {
            self.finish = match self.api {
                Api::Chat => &d["choices"][0]["finish_reason"],
                Api::Responses => &d["status"],
                Api::Anthropic => &d["stop_reason"],
            }
            .as_str()
            .unwrap_or("")
            .into();
            self.check_finish()?;
        }
        match self.api {
            Api::Chat => {
                let choices = d["choices"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                if let Some(c) = choices.iter().find(|c| c["index"] == 0).or(choices.first()) {
                    let delta = &c[if json { "message" } else { "delta" }];
                    if !delta["reasoning"].is_null() || !delta["reasoning_content"].is_null() {
                        self.meter.reasoning.get_or_insert(ms);
                    }
                    if delta["refusal"].as_str().is_some_and(|v| !v.is_empty()) {
                        return Err(REFUSED.into());
                    }
                    if let Some(v) = c["finish_reason"].as_str() {
                        self.finish = v.into();
                    }
                    self.append(delta["content"].as_str().unwrap_or(""), ms);
                }
            }
            Api::Anthropic => {
                let block = &d["content_block"];
                let delta = &d["delta"];
                if matches!(
                    block["type"].as_str(),
                    Some("thinking" | "redacted_thinking")
                ) || delta["type"] == "thinking_delta"
                {
                    self.meter.reasoning.get_or_insert(ms);
                }
                if json {
                    for b in d["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|b| b["type"] == "text")
                    {
                        self.append(b["text"].as_str().unwrap_or(""), ms);
                    }
                }
                match kind {
                    "message_start" => self.metadata(&d["message"]),
                    "content_block_start" if block["type"] == "text" => {
                        self.append(block["text"].as_str().unwrap_or(""), ms)
                    }
                    "content_block_delta" if delta["type"] == "text_delta" => {
                        self.append(delta["text"].as_str().unwrap_or(""), ms)
                    }
                    "message_delta" => {
                        if let Some(v) = delta["stop_reason"].as_str() {
                            self.finish = v.into();
                        }
                    }
                    "message_stop" => self.terminal = true,
                    _ => {}
                }
            }
            Api::Responses => {
                let resp = if json { d } else { &d["response"] };
                self.metadata(resp);
                if kind.starts_with("response.reasoning") {
                    self.meter.reasoning.get_or_insert(ms);
                }
                if kind == "response.failed"
                    || resp["status"] == "failed"
                    || (kind == "response.incomplete" && self.expected.is_some())
                {
                    return Err(format!(
                        "Responses request did not complete: {}.",
                        detail(resp).unwrap_or(kind)
                    ));
                }
                if kind == "response.output_text.delta" {
                    self.append(d["delta"].as_str().unwrap_or(""), ms);
                }
                if kind == "response.output_item.done" && self.reply.raw.is_empty() {
                    self.append(&output_text(std::iter::once(&d["item"])), ms);
                }
                if json || matches!(kind, "response.completed" | "response.incomplete") {
                    self.terminal = true;
                    self.finish = resp["status"].as_str().unwrap_or("completed").into();
                    let full = output_text(resp["output"].as_array().into_iter().flatten());
                    if !full.is_empty() && self.sealed.is_none() && full != self.reply.raw {
                        if let Some(rest) = full.strip_prefix(&self.reply.raw) {
                            self.append(rest, ms);
                        } else {
                            self.reply.raw.clear();
                            self.numbers = Default::default();
                            self.append(&full, ms);
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn frame(&mut self, bytes: &[u8], ms: f64) -> Result<(), String> {
        let s = String::from_utf8_lossy(bytes);
        let payload = s
            .split(['\r', '\n'])
            .filter_map(|l| l.strip_prefix("data:"))
            .collect::<Vec<_>>()
            .join("\n");
        match payload.trim() {
            "" => Ok(()),
            "[DONE]" => {
                self.terminal = true;
                Ok(())
            }
            _ => self.event(
                &serde_json::from_str(&payload)
                    .map_err(|_| "The SSE response contains invalid JSON.")?,
                ms,
                false,
            ),
        }
    }
    fn finish(mut self, result: Result<(), String>, key: &str) -> Reply {
        if self.sealed.is_none() {
            let result = result.and_then(|_| {
                let Some(expected) = self.expected else {
                    return Ok(());
                };
                self.check_finish()?;
                let count = parse_numbers(&self.reply.raw).len();
                self.reply.count = count.min(expected);
                if count >= expected {
                    self.seal(expected);
                    #[cfg(test)]
                    {
                        self.reply.truncated = count > expected;
                    }
                }
                let need = minimum_numbers(expected as u64) as usize;
                if count < need {
                    return Err(format!(
                        "Too few valid numbers: {count}; need at least {need}."
                    ));
                }
                Ok(())
            });
            self.reply.error = result.err().map(|e| clean(&e, key));
            if self.sealed.is_none() {
                self.reply.accepted_text = self.reply.raw.clone();
            }
        }
        self.meter.finish(&mut self.reply);
        if self.sealed.is_some() {
            self.reply.raw.truncate(self.sealed_len);
        }
        self.reply
    }

    async fn read(
        &mut self,
        mut response: reqwest::Response,
        start: Instant,
        mut progress: impl FnMut(usize),
    ) -> Result<(), String> {
        let status = response.status();
        let mut sse = if !status.is_success() {
            Some(false)
        } else if response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|s| s.to_ascii_lowercase().contains("text/event-stream"))
        {
            Some(true)
        } else {
            None
        };
        let mut buf = Vec::new();
        let mut total = 0;
        let mut scan = 0;
        while !self.terminal {
            let wait = self
                .sealed
                .map(|t| Duration::from_millis(1500).saturating_sub(t.elapsed()))
                .unwrap_or(Duration::from_secs(120));
            if wait.is_zero() {
                break;
            }
            let chunk = tokio::time::timeout(wait, response.chunk())
                .await
                .map_err(|_| "Stream timed out")?
                .map_err(|_| "Stream interrupted")?;
            let ms = start.elapsed().as_secs_f64() * 1000.;
            let Some(chunk) = chunk else {
                if sse.is_none() {
                    sse = sniff_sse(&buf, true);
                }
                if sse == Some(true) && !buf.is_empty() {
                    let mut from = 0;
                    while scan < buf.len() && !self.terminal {
                        let tail = &buf[scan..];
                        let sep = if tail.starts_with(b"\r\n\r\n") {
                            4
                        } else if tail.starts_with(b"\n\n") || tail.starts_with(b"\r\r") {
                            2
                        } else {
                            0
                        };
                        if sep == 0 {
                            scan += 1;
                            continue;
                        }
                        self.frame(&buf[from..scan], ms)?;
                        scan += sep;
                        from = scan;
                    }
                    if !self.terminal && from < buf.len() {
                        self.frame(&buf[from..], ms)?;
                    }
                    progress(self.reply.count);
                }
                break;
            };
            total += chunk.len();
            if total > 4 * 1024 * 1024 {
                return Err("Fingerprint response too large".into());
            }
            buf.extend_from_slice(&chunk);
            if !status.is_success() && buf.len() > 16384 {
                break;
            }
            if sse.is_none() {
                sse = sniff_sse(&buf, false);
            }
            if sse != Some(true) {
                continue;
            }
            #[cfg(test)]
            self.reply.first_byte_ms.get_or_insert(ms as u64);
            let mut from = 0;
            while scan < buf.len() && !self.terminal {
                let tail = &buf[scan..];
                let sep = if tail.starts_with(b"\r\n\r\n") {
                    4
                } else if tail.starts_with(b"\n\n") || tail.starts_with(b"\r\r") {
                    2
                } else {
                    0
                };
                if sep == 0 {
                    scan += 1;
                    continue;
                }
                self.frame(&buf[from..scan], ms)?;
                scan += sep;
                from = scan;
            }
            buf.drain(..from);
            scan = (scan - from).saturating_sub(3);
            progress(self.reply.count);
        }
        if !status.is_success() {
            let data: Value = serde_json::from_slice(&buf).unwrap_or_default();
            return Err(format!(
                "HTTP {}: {}",
                status.as_u16(),
                detail(&data).unwrap_or("Request failed.")
            ));
        }
        if sse != Some(true) {
            let data: Value = serde_json::from_slice(&buf)
                .map_err(|_| "The server did not return valid JSON or SSE.")?;
            #[cfg(test)]
            {
                self.reply.first_byte_ms = Some(start.elapsed().as_millis() as u64);
            }
            self.event(&data, start.elapsed().as_secs_f64() * 1000., true)?;
        }
        Ok(())
    }
}

pub(super) async fn consume(
    response: reqwest::Response,
    api: Api,
    expected: Option<usize>,
    start: Instant,
    key: &str,
    progress: impl FnMut(usize),
) -> Reply {
    let mut decoder = Decoder::new(api, expected);
    let result = tokio::time::timeout(
        Duration::from_secs(if expected.is_some() { 900 } else { 90 }),
        decoder.read(response, start, progress),
    )
    .await
    .unwrap_or_else(|_| Err("Stream timed out".into()));
    decoder.finish(result, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn split_digits_and_late_error() {
        let mut d = Decoder::new(Api::Responses, Some(80));
        d.append(&format!("{}3", "1 ".repeat(79)), 100.);
        assert_eq!(d.reply.count, 79);
        d.append("55 ", 300.);
        d.append(" 10 ", 400.);
        let out = d.finish(Err("broken".into()), "");
        assert!(out.error.is_none());
        assert_eq!(out.count, 80);
        assert!(out.accepted_text.ends_with("355"));
        assert_eq!(out.ttft, Some(100));
        assert!(out.speed.is_none() && out.model.is_none() && out.usage.is_none());
    }

    #[test]
    fn meter_and_messages_usage() {
        let mut d = Decoder::new(Api::Anthropic, Some(80));
        d.event(&json!({"type":"message_start","message":{"model":"actual","usage":{"input_tokens":3,"cache_read_input_tokens":10}}}),5.,false).unwrap();
        for t in [100., 200., 300., 400.] {
            d.append(&"1 ".repeat(20), t);
        }
        d.event(
            &json!({"type":"message_delta","usage":{"input_tokens":null,"output_tokens":160}}),
            700.,
            false,
        )
        .unwrap();
        let out = d.finish(Ok(()), "");
        assert_eq!(out.speed, Some(400.));
        assert!(!out.estimated);
        assert_eq!(out.model.as_deref(), Some("actual"));
        assert_eq!(out.usage.unwrap()["input_tokens"], 3);
    }

    #[tokio::test]
    async fn missing_content_type_codex_sse_and_case_insensitive_header() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let nums = (1..=80).map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
        let sse_body = format!(
            "event: response.created\ndata: {{\"type\":\"response.created\",\"response\":{{\"id\":\"resp_1\",\"model\":\"gpt-6.3-astra\"}}}}\n\n\
             event: response.output_text.delta\ndata: {{\"type\":\"response.output_text.delta\",\"delta\":\"{nums}\"}}\n\n\
             event: response.completed\ndata: {{\"type\":\"response.completed\",\"response\":{{\"id\":\"resp_1\",\"model\":\"gpt-6.3-astra\",\"status\":\"completed\",\"usage\":{{\"input_tokens\":26,\"output_tokens\":90}}}}}}\n\n"
        );
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        for (hdr, body, expect_ok) in [
            ("", sse_body.as_str(), true),
            ("Content-Type: Text/Event-Stream; charset=UTF-8\r\n", sse_body.as_str(), true),
            ("", "<html>blocked</html>", false),
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let wire = format!(
                "HTTP/1.1 200 OK\r\n{hdr}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let _ = stream.read(&mut [0; 1024]).await;
                for part in wire.as_bytes().chunks(3) {
                    if stream.write_all(part).await.is_err() {
                        break;
                    }
                }
            });
            let reply = consume(
                client.post(format!("http://{addr}")).send().await.unwrap(),
                Api::Responses,
                Some(80),
                Instant::now(),
                "",
                |_| {},
            )
            .await;
            if expect_ok {
                assert!(reply.error.is_none(), "unexpected error: {:?}", reply.error);
                assert_eq!(reply.count, 80);
                assert_eq!(reply.model.as_deref(), Some("gpt-6.3-astra"));
                assert_eq!(reply.id.as_deref(), Some("resp_1"));
                assert_eq!(reply.usage.as_ref().and_then(|u| u["input_tokens"].as_u64()), Some(26));
            } else {
                assert_eq!(
                    reply.error.as_deref(),
                    Some("The server did not return valid JSON or SSE.")
                );
            }
        }
    }

    #[tokio::test]
    #[ignore = "requires DUBIAS_REF"]
    async fn official_streams() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let file = std::path::PathBuf::from(std::env::var_os("DUBIAS_REF").unwrap())
            .join("sdk/conformance/streams.json");
        let cases: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        for case in cases["cases"].as_array().unwrap() {
            let api = match case["api"].as_str().unwrap() {
                "chat_completions" => Api::Chat,
                "messages" => Api::Anthropic,
                _ => Api::Responses,
            };
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let r = &case["response"];
            let body = r["body"].as_str().unwrap();
            let wire=format!("HTTP/1.1 {} X\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",r["status"],r["content_type"].as_str().unwrap(),body.len(),body);
            tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                stream.read(&mut [0; 1024]).await.unwrap();
                for part in wire.as_bytes().chunks(47) {
                    if stream.write_all(part).await.is_err() {
                        break;
                    }
                }
            });
            let start = Instant::now();
            let response = client.post(format!("http://{addr}")).send().await.unwrap();
            let reply = consume(
                response,
                api,
                Some(case["expected_count"].as_u64().unwrap() as usize),
                start,
                "test-key",
                |_| {},
            )
            .await;
            let state = if reply.error.is_some() {
                "failed"
            } else if reply.truncated {
                "truncated"
            } else {
                "complete"
            };
            let actual = json!({"state":state,"text":reply.accepted_text,"raw_text":reply.raw,"count":reply.count,"first_byte_ms":reply.first_byte_ms.map(|_|0),"response_model":reply.model,"response_id":reply.id,"error":reply.error});
            assert_eq!(actual, case["expected"], "{}", case["name"]);
        }
        println!("streams={} exact", cases["cases"].as_array().unwrap().len());
    }
}
