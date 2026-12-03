//! Transport metadata only: never log payloads, destinations or error display strings.
use super::{entry, logger, protocol};
use std::{
    io,
    pin::Pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    task::{Context, Poll},
    time::Instant,
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

tokio::task_local! { static CURRENT: uuid::Uuid; }

fn tls_cause(error: &io::Error) -> &'static str {
    let mut source = error
        .get_ref()
        .map(|value| value as &(dyn std::error::Error + 'static));
    for _ in 0..8 {
        let Some(current) = source else {
            break;
        };
        if let Some(tls) = current.downcast_ref::<rustls::Error>() {
            return match tls {
                rustls::Error::InvalidCertificate(_) => "invalid_certificate",
                rustls::Error::InvalidMessage(_) => "invalid_message",
                rustls::Error::AlertReceived(_) => "peer_alert",
                rustls::Error::PeerIncompatible(_) => "peer_incompatible",
                rustls::Error::PeerMisbehaved(_) => "peer_misbehaved",
                rustls::Error::NoCertificatesPresented => "no_certificates",
                _ => "other_tls_error",
            };
        }
        source = if let Some(nested) = current.downcast_ref::<io::Error>() {
            nested
                .get_ref()
                .map(|value| value as &(dyn std::error::Error + 'static))
        } else {
            current.source()
        };
    }
    "not_exposed"
}

pub(super) fn upstream_socket(port: u16) {
    let id = CURRENT.try_with(|id| *id).ok();
    logger::log_info(&format!(
        "[CodexProxy] upstream_socket: connection_id={id:?}, upstream_source_port={port}"
    ));
}

pub(super) fn io_failed(stage: &'static str, error: &io::Error) -> &'static str {
    let id = CURRENT.try_with(|id| *id).ok();
    logger::log_warn(&format!(
        "[CodexProxy] transport_io_error: connection_id={id:?}, stage={stage}, io_kind={:?}, os_code={:?}, tls_cause={}",
        error.kind(), error.raw_os_error(), tls_cause(error)
    ));
    "PROXY_CONNECT_FAILED"
}

pub(super) fn protocol_reply(stage: &'static str, status: Option<u16>) {
    let id = CURRENT.try_with(|id| *id).ok();
    logger::log_info(&format!(
        "[CodexProxy] upstream_reply: connection_id={id:?}, stage={stage}, status={status:?}"
    ));
}

pub(super) struct Connection {
    id: uuid::Uuid,
    started: Instant,
    entry_port: u16,
    source_port: u16,
    stage: Mutex<&'static str>,
    finished: AtomicBool,
}

impl Connection {
    pub(super) fn new(entry_port: u16, source_port: u16) -> Self {
        Self {
            id: uuid::Uuid::new_v4(),
            started: Instant::now(),
            entry_port,
            source_port,
            stage: Mutex::new("accepted"),
            finished: AtomicBool::new(false),
        }
    }

    pub(super) fn phase(&self, stage: &'static str) {
        if let Ok(mut current) = self.stage.lock() {
            *current = stage;
        }
        logger::log_info(&format!(
            "[CodexProxy] connection_stage: {}",
            self.context(None, stage)
        ));
    }

    pub(super) async fn run(
        &self,
        work: impl std::future::Future<Output = Result<(), String>>,
    ) -> Result<(), String> {
        logger::log_info(&format!("[CodexProxy] diagnostic_session: schema=2, host_pid={}, app_version={}, connection_id={}", std::process::id(), env!("CARGO_PKG_VERSION"), self.id));
        self.phase("accepted");
        let result = CURRENT.scope(self.id, work).await;
        self.finished.store(true, Ordering::Relaxed);
        let stage = self.stage.lock().map(|value| *value).unwrap_or("unknown");
        logger::log_info(&format!(
            "[CodexProxy] connection_end: {}, outcome={}, code={}",
            self.context(None, stage),
            if result.is_ok() {
                "returned_ok"
            } else {
                "returned_error"
            },
            result
                .as_ref()
                .err()
                .map(|error| entry::safe_error(error))
                .unwrap_or_default()
        ));
        result
    }

    fn context(&self, protocol: Option<protocol::Protocol>, stage: &str) -> String {
        format!(
            "connection_id={}, entry_port={}, source_port={}, protocol={}, stage={}, elapsed_ms={}",
            self.id,
            self.entry_port,
            self.source_port,
            protocol.map(|value| value.label()).unwrap_or("unknown"),
            stage,
            self.started.elapsed().as_millis()
        )
    }

    pub(super) fn route(&self, tunnel_id: Option<uuid::Uuid>, upstream_source_port: Option<u16>) {
        logger::log_info(&format!(
            "[CodexProxy] relay_route: connection_id={}, tunnel_id={tunnel_id:?}, upstream_source_port={upstream_source_port:?}", self.id
        ));
    }

    pub(super) fn failed(&self, protocol: Option<protocol::Protocol>, stage: &str, error: &str) {
        logger::log_warn(&format!(
            "[CodexProxy] 桌面代理连接失败: {}, error={}",
            self.context(protocol, stage),
            entry::safe_error(error)
        ));
    }

    pub(super) async fn relay<A, B>(
        &self,
        protocol: protocol::Protocol,
        client: &mut A,
        upstream: &mut B,
    ) -> io::Result<()>
    where
        A: AsyncRead + AsyncWrite + Unpin,
        B: AsyncRead + AsyncWrite + Unpin,
    {
        logger::log_info(&format!(
            "[CodexProxy] relay_start: {}",
            self.context(Some(protocol), "relay")
        ));
        let mut client = ObservedIo::new(client, self.started).with_context(self.id, "client");
        let mut upstream =
            ObservedIo::new(upstream, self.started).with_context(self.id, "upstream");
        let result = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
        client.finished = true;
        upstream.finished = true;
        // EOF is a TCP observation, not confirmation of a TLS close_notify or a complete response.
        let detail = format!(
            "{}, client={:?}, upstream={:?}",
            self.context(Some(protocol), "relay"),
            client.stats,
            upstream.stats
        );
        match &result {
            Ok(_) => logger::log_info(&format!(
                "[CodexProxy] relay_end: outcome=tcp_eof, {detail}"
            )),
            Err(error) => {
                logger::log_warn(&format!(
                "[CodexProxy] relay_end: outcome=io_error, io_kind={:?}, os_code={:?}, {detail}",
                error.kind(), error.raw_os_error()))
            }
        }
        result.map(|_| ())
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if !self.finished.load(Ordering::Relaxed) {
            let stage = self.stage.lock().map(|value| *value).unwrap_or("unknown");
            logger::log_warn(&format!(
                "[CodexProxy] connection_end: {}, outcome=task_dropped",
                self.context(None, stage)
            ));
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct IoStats {
    read_bytes: u64,
    written_bytes: u64,
    first_read_ms: Option<u128>,
    last_read_ms: Option<u128>,
    last_write_ms: Option<u128>,
    eof_ms: Option<u128>,
    error_operation: Option<&'static str>,
}

struct ObservedIo<S> {
    inner: S,
    started: Instant,
    stats: IoStats,
    context: Option<(uuid::Uuid, &'static str)>,
    finished: bool,
}

impl<S> ObservedIo<S> {
    fn new(inner: S, started: Instant) -> Self {
        Self {
            inner,
            started,
            stats: IoStats::default(),
            context: None,
            finished: false,
        }
    }
}

impl<S> ObservedIo<S> {
    fn with_context(mut self, id: uuid::Uuid, side: &'static str) -> Self {
        self.context = Some((id, side));
        self
    }

    fn event(&self, operation: &'static str, error: Option<&io::Error>) {
        if let Some((id, side)) = self.context {
            // Fixed metadata only: an arbitrary io::Error message can contain credentials.
            logger::log_info(&format!(
                "[CodexProxy] relay_event: connection_id={id}, side={side}, operation={operation}, elapsed_ms={}, read_idle_ms={:?}, io_kind={:?}, os_code={:?}, tls_cause={}, stats={:?}",
                self.started.elapsed().as_millis(),
                self.stats.last_read_ms.map(|last| self.started.elapsed().as_millis().saturating_sub(last)),
                error.map(io::Error::kind), error.and_then(io::Error::raw_os_error), error.map(tls_cause).unwrap_or("none"), self.stats
            ));
        }
    }

    fn failed(&mut self, operation: &'static str, error: &io::Error) {
        if self.stats.error_operation.is_none() {
            self.stats.error_operation = Some(operation);
            self.event(operation, Some(error));
        }
    }
}

impl<S> Drop for ObservedIo<S> {
    fn drop(&mut self) {
        if !self.finished {
            self.event("relay_dropped_snapshot", None);
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for ObservedIo<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let before = buf.filled().len();
        let remaining = buf.remaining();
        let result = Pin::new(&mut this.inner).poll_read(cx, buf);
        match &result {
            Poll::Ready(Ok(())) => {
                let bytes = buf.filled().len() - before;
                this.stats.read_bytes += bytes as u64;
                if bytes > 0 {
                    let now = this.started.elapsed().as_millis();
                    this.stats.first_read_ms.get_or_insert(now);
                    this.stats.last_read_ms = Some(now);
                }
                if bytes == 0 && remaining > 0 && this.stats.eof_ms.is_none() {
                    this.stats.eof_ms = Some(this.started.elapsed().as_millis());
                    this.event("read_eof", None);
                }
            }
            Poll::Ready(Err(error)) => this.failed("read", error),
            Poll::Pending => {}
        }
        result
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for ObservedIo<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let result = Pin::new(&mut this.inner).poll_write(cx, buf);
        match &result {
            Poll::Ready(Ok(bytes)) => {
                this.stats.written_bytes += *bytes as u64;
                if *bytes > 0 {
                    this.stats.last_write_ms = Some(this.started.elapsed().as_millis());
                }
            }
            Poll::Ready(Err(error)) => this.failed("write", error),
            Poll::Pending => {}
        }
        result
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let result = Pin::new(&mut this.inner).poll_flush(cx);
        if let Poll::Ready(Err(error)) = &result {
            this.failed("flush", error);
        }
        result
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let result = Pin::new(&mut this.inner).poll_shutdown(cx);
        if let Poll::Ready(Err(error)) = &result {
            this.failed("shutdown", error);
        }
        result
    }
}
