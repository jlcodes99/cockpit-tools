//! Reduce bounded engine stderr to fixed codes; raw lines are never logged or persisted.
use regex::Regex;
use std::sync::{
    atomic::{AtomicBool, AtomicU8, Ordering},
    Arc, LazyLock, Mutex, OnceLock, Weak,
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
    // Keep the failure category, never paths, addresses or configuration contents.
    // These details are diagnostic only. They do not participate in readiness checks.
    if s.contains("address already in use")
        || s.contains("only one usage of each socket address")
        || s.contains("wsaeaddrinuse")
        || s.contains("os error 10048")
    {
        Some("address_in_use")
    } else if s.contains("forbidden by its access permissions")
        || s.contains("wsaeacces")
        || s.contains("os error 10013")
    {
        Some("socket_access_denied")
    } else if s.contains("permission denied") || s.contains("access is denied") {
        Some("access_denied")
    } else if s.contains("no such file or directory")
        || s.contains("cannot find the file specified")
    {
        Some("file_missing")
    } else if s.contains("connection reset") {
        Some("connection_reset")
    } else if s.contains("broken pipe") {
        Some("broken_pipe")
    } else if s.contains("unexpected eof") {
        Some("unexpected_eof")
    } else if s.contains("timeout") || s.contains("timed out") {
        Some("timeout")
    } else {
        code(classify(line)).or_else(|| {
            if s.contains("level=fatal") || s.starts_with("fatal:") || s.starts_with("panic:") {
                Some("engine_fatal")
            } else if s.contains("level=warning") || s.contains("level=error") {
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

// Both pipes end on termination. Record one exit for this child, and keep
// the first stop request separate from the later lease drop.
pub(crate) struct ProcessTrace {
    id: uuid::Uuid,
    started: std::time::Instant,
    stop: OnceLock<&'static str>,
    exit_reported: AtomicBool,
}

impl ProcessTrace {
    pub(crate) fn new(id: uuid::Uuid) -> Self {
        Self {
            id,
            started: std::time::Instant::now(),
            stop: OnceLock::new(),
            exit_reported: AtomicBool::new(false),
        }
    }

    pub(crate) fn stopping(&self, child: &Mutex<Child>, reason: &'static str) {
        if self.stop.set(reason).is_err() {
            return;
        }
        let state = match child.try_lock().ok().map(|mut c| c.try_wait()) {
            Some(Ok(Some(status))) => format!("already_exited({status})"),
            Some(Ok(None)) => "running".to_owned(),
            _ => "unknown".to_owned(),
        };
        super::logger::log_info(&format!(
            "[ProxyEngine] stop_requested: tunnel_id={}, reason={reason}, elapsed_ms={}, before_stop={state}",
            self.id, self.started.elapsed().as_millis()
        ));
    }

    fn exit_message(&self, source: &str, status: std::process::ExitStatus) -> Option<String> {
        if self.exit_reported.swap(true, Ordering::Relaxed) {
            return None;
        }
        Some(format!(
            "[ProxyEngine] process_exit: tunnel_id={}, source={source}, exit_status={status}, elapsed_ms={}, stop_requested={}",
            self.id, self.started.elapsed().as_millis(), self.stop.get().copied().unwrap_or("none")
        ))
    }
}

pub(crate) fn read_with_providers(
    mut stderr: impl tokio::io::AsyncRead + Unpin + Send + 'static,
    status: Arc<AtomicU8>,
    trace: Arc<ProcessTrace>,
    source: &'static str,
    process: Weak<Mutex<Child>>,
    providers: Option<Arc<ProviderProgress>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let tunnel_id = trace.id;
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
                observe_process_exit(&process, &trace, source).await;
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
    process: &Weak<Mutex<Child>>,
    trace: &ProcessTrace,
    source: &'static str,
) {
    let id = trace.id;
    for _ in 0..10 {
        let state = process.upgrade().and_then(|child| {
            let mut child = child.try_lock().ok()?;
            child.try_wait().ok().flatten()
        });
        if let Some(status) = state {
            if let Some(message) = trace.exit_message(source, status) {
                if trace.stop.get().is_some() {
                    super::logger::log_info(&message);
                } else {
                    super::logger::log_warn(&message);
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_diagnostics_classify_without_exposing_input_or_changing_engine_status() {
        for (line, expected) in [
            ("listen tcp secret:123: bind: address already in use", "address_in_use"),
            ("listen udp secret:123: An attempt was made to access a socket in a way forbidden by its access permissions.", "socket_access_denied"),
            ("open secret: Access is denied.", "access_denied"),
            ("open secret: The system cannot find the file specified.", "file_missing"),
            ("level=fatal msg=secret", "engine_fatal"),
        ] {
            assert_eq!(transport_code(line.as_bytes()), Some(expected));
            assert_eq!(classify(line.as_bytes()), 0);
        }
        assert_eq!(transport_code(b"level=info msg=secret"), None);
    }

    #[test]
    fn exit_reports_are_per_process_and_preserve_the_first_stop_reason() {
        let first = ProcessTrace::new(uuid::Uuid::new_v4());
        let second = ProcessTrace::new(uuid::Uuid::new_v4());
        first.stop.set("explicit_stop").unwrap();
        assert!(first.stop.set("lease_drop").is_err());
        let exit = std::process::ExitStatus::default();
        let first_line = first.exit_message("stdout", exit).unwrap();
        assert!(first_line.contains("stop_requested=explicit_stop"));
        assert!(first_line.contains("elapsed_ms="));
        assert!(first.exit_message("stderr", exit).is_none());
        let second_line = second.exit_message("stderr", exit).unwrap();
        assert!(second_line.contains("stop_requested=none"));
        assert!(!second_line.contains(&first.id.to_string()));
    }
}
