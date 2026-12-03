//! Reduce bounded engine stderr to fixed codes; raw lines are never logged or persisted.
use regex::Regex;
use std::sync::{
    atomic::{AtomicU8, Ordering},
    Arc, LazyLock, Mutex, Weak,
};
use tokio::{io::AsyncReadExt, process::Child};

/// Only retain provider identities and completion flags, never remote errors or URLs.
pub(crate) struct ProviderProgress {
    patterns: Vec<(String, String, Vec<String>)>,
    failed: Mutex<std::collections::HashSet<(String, String)>>,
}
impl ProviderProgress {
    pub(crate) fn new(config: &serde_json::Value) -> Self {
        let mut patterns = Vec::new();
        for kind in ["proxy", "rule"] {
            if let Some(entries) = config[format!("{kind}-providers")].as_object() {
                for name in entries.keys() {
                    let pattern = format!("initial {kind} provider {name} error:");
                    let escaped = serde_json::to_string(&pattern).expect("string serialization");
                    patterns.push((
                        kind.to_owned(),
                        name.clone(),
                        vec![pattern, escaped[1..escaped.len() - 1].to_owned()],
                    ));
                }
            }
        }
        Self {
            patterns,
            failed: Mutex::new(Default::default()),
        }
    }
    fn observe(&self, line: &[u8]) {
        let line = String::from_utf8_lossy(line);
        if !line.contains("initial ") || !line.contains(" error:") {
            return;
        }
        if let Ok(mut failed) = self.failed.lock() {
            for (kind, name, patterns) in &self.patterns {
                if patterns.iter().any(|pattern| line.contains(pattern)) {
                    failed.insert((kind.clone(), name.clone()));
                }
            }
        }
    }
    pub(crate) fn failed(&self, kind: &str, name: &str) -> bool {
        self.failed
            .lock()
            .is_ok_and(|failed| failed.contains(&(kind.to_owned(), name.to_owned())))
    }
}
pub fn classify(line: &[u8]) -> u8 {
    let s = String::from_utf8_lossy(line).to_ascii_lowercase();
    if s.contains("parse config error")
        && (s.contains("unsupport proxy type") || s.contains("unsupported proxy type"))
    {
        7
    } else if s.contains("parse config error") {
        8
    } else if s.contains("no ech config") {
        1
    } else if s.contains("certificate") || s.contains("x509:") {
        2
    } else if s.contains("no such interface")
        || s.contains("bind interface")
        || s.contains("device not found")
    {
        3
    } else if s.contains("dns")
        && (s.contains("failed") || s.contains("timeout") || s.contains("no such host"))
    {
        4
    } else if s.contains("handshake") {
        5
    } else if s.contains("connection refused") {
        6
    } else {
        0
    }
}
pub fn code(value: u8) -> Option<&'static str> {
    match value {
        1 => Some("PROXY_ECH_DNS"),
        2 => Some("PROXY_TLS_FAILED"),
        3 => Some("PROXY_INTERFACE_FAILED"),
        4 => Some("PROXY_DNS_FAILED"),
        5 => Some("PROXY_HANDSHAKE_FAILED"),
        6 => Some("PROXY_CONNECTION_REFUSED"),
        7 => Some("PROXY_UNSUPPORTED_PROTOCOL"),
        8 => Some("PROXY_ENGINE_CONFIG_INVALID"),
        _ => None,
    }
}
fn transport_code(line: &[u8]) -> Option<&'static str> {
    let s = String::from_utf8_lossy(line).to_ascii_lowercase();
    if s.contains("connection reset") {
        Some("connection_reset")
    } else if s.contains("broken pipe") {
        Some("broken_pipe")
    } else if s.contains("unexpected eof") {
        Some("unexpected_eof")
    } else if s.contains("timeout") || s.contains("timed out") {
        Some("timeout")
    } else {
        code(classify(line)).or_else(|| {
            if s.contains("level=warning") || s.contains("level=error") || s.contains("level=fatal")
            {
                Some("unclassified_engine_warning")
            } else {
                None
            }
        })
    }
}

fn local_source_port(line: &[u8]) -> Option<u16> {
    // Only the loopback source preceding Mihomo's arrow; never a destination or URL.
    static SOURCE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?:^|[\s"])(?:127\.0\.0\.1|\[::1\]):([0-9]{1,5})\s+-->"#)
            .expect("static proxy source regex")
    });
    let text = String::from_utf8_lossy(line);
    SOURCE.captures(&text)?.get(1)?.as_str().parse().ok()
}

fn record(line: &[u8], status: &AtomicU8, tunnel_id: uuid::Uuid, source: &'static str) {
    let c = classify(line);
    if c != 0 {
        status.store(c, Ordering::Relaxed);
    }
    if let Some(code) = transport_code(line) {
        super::logger::log_warn(&format!(
            "[ProxyEngine] transport_error: tunnel_id={tunnel_id}, source={source}, code={code}, upstream_source_port={:?}", local_source_port(line)
        ));
    }
}

pub fn read(
    stderr: impl tokio::io::AsyncRead + Unpin + Send + 'static,
    status: Arc<AtomicU8>,
    tunnel_id: uuid::Uuid,
    source: &'static str,
    process: Option<Weak<Mutex<Child>>>,
) -> tokio::task::JoinHandle<()> {
    read_with_providers(stderr, status, tunnel_id, source, process, None)
}

pub(crate) fn read_with_providers(
    mut stderr: impl tokio::io::AsyncRead + Unpin + Send + 'static,
    status: Arc<AtomicU8>,
    tunnel_id: uuid::Uuid,
    source: &'static str,
    process: Option<Weak<Mutex<Child>>>,
    providers: Option<Arc<ProviderProgress>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut buffer = [0u8; 512];
        let mut line = Vec::with_capacity(4096);
        let mut overflow = false;
        loop {
            let n = match stderr.read(&mut buffer).await {
                Ok(n) => n,
                Err(error) => {
                    super::logger::log_warn(&format!("[ProxyEngine] log_reader_end: tunnel_id={tunnel_id}, source={source}, outcome=io_error, io_kind={:?}, os_code={:?}", error.kind(), error.raw_os_error()));
                    break;
                }
            };
            if n == 0 {
                if overflow {
                    super::logger::log_warn(&format!("[ProxyEngine] log_line_discarded: tunnel_id={tunnel_id}, source={source}, reason=over_4096_bytes"));
                }
                if !overflow && !line.is_empty() {
                    if let Some(providers) = &providers {
                        providers.observe(&line);
                    }
                    record(&line, &status, tunnel_id, source);
                }
                super::logger::log_info(&format!("[ProxyEngine] log_reader_end: tunnel_id={tunnel_id}, source={source}, outcome=eof"));
                observe_process_exit(process.as_ref(), tunnel_id, source).await;
                break;
            }
            for byte in &buffer[..n] {
                if *byte == b'\n' {
                    if !overflow {
                        if let Some(providers) = &providers {
                            providers.observe(&line);
                        }
                        record(&line, &status, tunnel_id, source);
                    }
                    if overflow {
                        super::logger::log_warn(&format!("[ProxyEngine] log_line_discarded: tunnel_id={tunnel_id}, source={source}, reason=over_4096_bytes"));
                    }
                    line.clear();
                    overflow = false;
                } else if line.len() < 4096 {
                    line.push(*byte)
                } else {
                    overflow = true;
                }
            }
        }
    })
}
// EOF on a pipe may precede process reaping briefly. No standing poller or strong lease.
async fn observe_process_exit(
    process: Option<&Weak<Mutex<Child>>>,
    id: uuid::Uuid,
    source: &'static str,
) {
    let Some(process) = process else {
        return;
    };
    for _ in 0..10 {
        let state = process.upgrade().and_then(|child| {
            let mut child = child.try_lock().ok()?;
            child.try_wait().ok().flatten()
        });
        if let Some(status) = state {
            super::logger::log_warn(&format!(
                "[ProxyEngine] process_exit: tunnel_id={id}, source={source}, exit_status={status}"
            ));
            return;
        }
        if process.strong_count() == 0 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    super::logger::log_info(&format!(
        "[ProxyEngine] process_exit_unconfirmed: tunnel_id={id}, source={source}"
    ));
}
