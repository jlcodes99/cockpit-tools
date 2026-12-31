//! Give a large HTTP request time to make bounded local send progress.
//!
//! Body polling is not a remote acknowledgement or evidence about execution.
//! It changes only the opening timer, never retry/replay eligibility. Small
//! bodies retain their reusable reqwest bodies unchanged.
use std::{
    error::Error as _,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
    time::Duration,
};

use axum::http::{header, HeaderValue};
use hyper::body::{Body as HttpBody, Bytes, Frame, SizeHint};
use tokio::time::Instant;

use super::{connection_error::LARGE_REQUEST_BYTES, deadline::Deadline};

pub(super) const MIN_BYTES: usize = 8 * 1024 * 1024;
const CHUNK_BYTES: usize = 64 * 1024;

struct Credit {
    polled: Option<(u64, u64)>,
    used: Duration,
    limit: Duration,
    base: Instant,
    hard: Instant,
}

impl Credit {
    fn deadline(&self) -> Instant {
        self.base
            .checked_add(self.used)
            .unwrap_or(self.hard)
            .min(self.hard)
    }
}

/// One attempt owns this budget, including a validated compression fallback.
/// The original total/overload deadline and outer network recovery fence win.
pub(super) struct Opening {
    base: Instant,
    credit: Arc<Mutex<Credit>>,
}

impl Opening {
    pub(super) fn new(base: Instant, total: Deadline, extra: Duration) -> Self {
        let hard = total.cap(base.checked_add(extra).unwrap_or(base));
        Self {
            base: total.cap(base),
            credit: Arc::new(Mutex::new(Credit {
                polled: None,
                used: Duration::ZERO,
                limit: extra,
                base: total.cap(base),
                hard,
            })),
        }
    }

    // Compression fallback shares the first send's progress allowance.
    // Only the local queue wait pauses it. Never restart the allowance.
    pub(super) fn pause_for_queue(&mut self, waited: Duration, total: Deadline) {
        self.base = total.cap(self.base + waited);
        let mut credit = self.credit.lock().unwrap_or_else(|e| e.into_inner());
        credit.base = self.base;
        credit.hard = total.cap(credit.hard + waited);
    }

    pub(super) fn eligible(request: &reqwest::Request) -> bool {
        request
            .body()
            .and_then(reqwest::Body::as_bytes)
            .is_some_and(|bytes| bytes.len() >= MIN_BYTES)
    }

    /// Preserve reqwest's protocol-proven H2 NACK recovery for wrapped bodies
    /// below the large-request cap. Reqwest cannot clone the wrapper itself.
    pub(super) async fn execute(
        &self,
        client: &reqwest::Client,
        mut request: reqwest::Request,
    ) -> Result<reqwest::Response, reqwest::Error> {
        if !Self::eligible(&request) {
            return client.execute(request).await;
        }
        // Large bodies use the outer recovery allowance for transport retries.
        if request
            .body()
            .and_then(reqwest::Body::as_bytes)
            .is_some_and(|bytes| bytes.len() as u64 >= LARGE_REQUEST_BYTES)
        {
            return client.execute(self.track(request)).await;
        }
        let original = request
            .try_clone()
            .expect("reusable large body before wrapping");
        let timeout = request.timeout().copied();
        let started = Instant::now();
        for retry in 0..=2 {
            if retry > 0 {
                // Reqwest's explicit timeout covers its internal retries and
                // the eventual response body. Do not renew it on this clone.
                *request.timeout_mut() =
                    timeout.map(|timeout| timeout.saturating_sub(started.elapsed()));
            }
            match client.execute(self.track(request)).await {
                Err(error) if retry < 2 && protocol_nack(&error) => {
                    request = original.try_clone().expect("unchanged reusable backup");
                }
                result => return result,
            }
        }
        unreachable!("the last send always returns")
    }

    // Hyper polling is local progress only. It cannot establish receipt,
    // model execution or safety to replay.
    pub(super) fn progress(&self) -> Option<(u64, u64)> {
        self.credit.lock().unwrap_or_else(|e| e.into_inner()).polled
    }

    pub(super) fn track(&self, mut request: reqwest::Request) -> reqwest::Request {
        let Some(bytes) = request.body().and_then(reqwest::Body::as_bytes) else {
            return request;
        };
        if bytes.len() < MIN_BYTES {
            return request;
        }
        let len = bytes.len() as u64;
        self.credit.lock().unwrap_or_else(|e| e.into_inner()).polled = Some((0, len));
        let body = request.body_mut().take().expect("in-memory request body");
        *request.body_mut() = Some(reqwest::Body::wrap(ProgressBody {
            inner: body,
            pending: Bytes::new(),
            remaining: len,
            previous_poll: None,
            credit: self.credit.clone(),
        }));
        // A streaming wrapper must not turn the original fixed-length request
        // into chunked encoding. Content-Encoding and the actual bytes stay put.
        request.headers_mut().remove(header::TRANSFER_ENCODING);
        request.headers_mut().insert(
            header::CONTENT_LENGTH,
            HeaderValue::from_str(&len.to_string()).expect("u64 content length"),
        );
        request
    }

    pub(super) async fn run_if<F: Future>(
        &self,
        eligible: bool,
        future: F,
    ) -> Result<F::Output, ()> {
        if eligible {
            self.run(future).await
        } else {
            // Keep the original timeout_at readiness semantics for bodies
            // that do not use the progress wrapper.
            super::deadline::timeout_at(self.base, future)
                .await
                .map_err(|_| ())
        }
    }

    fn deadline(&self) -> Instant {
        self.credit
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .deadline()
    }

    pub(super) async fn run<F: Future>(&self, future: F) -> Result<F::Output, ()> {
        let mut future = Box::pin(future);
        loop {
            let deadline = self.deadline();
            if Instant::now() >= deadline {
                return Err(());
            }
            tokio::select! {
                biased;
                _ = tokio::time::sleep_until(deadline) => {
                    // Progress only extends this deadline. Recheck at the old
                    // deadline instead of waking the timer for every 64 KiB.
                    if Instant::now() >= self.deadline() {
                        return Err(());
                    }
                },
                result = &mut future => {
                    // A long synchronous poll cannot outrun the hard fence.
                    return if Instant::now() >= self.deadline() { Err(()) } else { Ok(result) };
                },
            }
        }
    }
}

fn protocol_nack(error: &reqwest::Error) -> bool {
    // Walk the typed source chain instead of hard-coding reqwest 0.12's
    // wrapper depth. Still require an exact typed remote H2 protocol NACK
    // (REFUSED_STREAM or GOAWAY(NO_ERROR)); never infer safety from text,
    // timeouts, local resets, HTTP statuses, or partial body writes.
    let mut current = error.source();
    while let Some(cause) = current {
        if let Some(h2) = cause.downcast_ref::<h2::Error>() {
            return h2.is_remote()
                && ((h2.is_reset() && h2.reason() == Some(h2::Reason::REFUSED_STREAM))
                    || (h2.is_go_away() && h2.reason() == Some(h2::Reason::NO_ERROR)));
        }
        current = cause.source();
    }
    false
}

struct ProgressBody {
    inner: reqwest::Body,
    pending: Bytes,
    remaining: u64,
    previous_poll: Option<Instant>,
    credit: Arc<Mutex<Credit>>,
}

impl ProgressBody {
    fn data(&mut self) -> Frame<Bytes> {
        let now = Instant::now();
        {
            let mut credit = self.credit.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((sent, total)) = &mut credit.polled {
                *sent = total.saturating_sub(self.remaining)
                    .saturating_add(self.pending.len().min(CHUNK_BYTES) as u64);
            }
            // A late poll cannot revive an expired opening. Do not park the
            // body here: early response headers can legitimately precede the
            // last upload frame, after the opening future has already returned.
            if let Some(previous) = self
                .previous_poll
                .replace(now)
                .filter(|_| now < credit.deadline())
            {
                credit.used = credit.used.saturating_add(now - previous).min(credit.limit);
            }
        }
        let bytes = self.pending.split_to(self.pending.len().min(CHUNK_BYTES));
        self.remaining = self.remaining.saturating_sub(bytes.len() as u64);
        Frame::data(bytes)
    }
}

impl HttpBody for ProgressBody {
    type Data = Bytes;
    type Error = reqwest::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        if !self.pending.is_empty() {
            return Poll::Ready(Some(Ok(self.data())));
        }
        match Pin::new(&mut self.inner).poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => match frame.into_data() {
                Ok(bytes) if !bytes.is_empty() => {
                    self.pending = bytes;
                    Poll::Ready(Some(Ok(self.data())))
                }
                Ok(bytes) => Poll::Ready(Some(Ok(Frame::data(bytes)))),
                Err(frame) => Poll::Ready(Some(Ok(frame))),
            },
            result => result,
        }
    }

    fn is_end_stream(&self) -> bool {
        self.pending.is_empty() && self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.remaining)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    #[tokio::test(start_paused = true)]
    async fn compression_retry_only_pauses_opening_clock_for_queue_wait() {
        let start = Instant::now();
        let total = Deadline::after(Duration::from_secs(24));
        let mut opening = Opening::new(
            start + Duration::from_secs(10),
            total,
            Duration::from_secs(10),
        );
        opening.credit.lock().unwrap().used = Duration::from_secs(4);
        opening.pause_for_queue(Duration::from_secs(7), total);
        assert_eq!(opening.deadline(), start + Duration::from_secs(21));
        opening.credit.lock().unwrap().used = Duration::from_secs(10);
        assert_eq!(opening.deadline(), start + Duration::from_secs(24));
    }

    #[tokio::test]
    async fn third_party_fixed_length_upload_earns_opening_credit() {
        let client = reqwest::Client::new();
        let base = Instant::now() + Duration::from_secs(10);
        let total = Deadline::after(Duration::from_secs(30));
        let opening = Opening::new(base, total, Duration::from_secs(10));
        let request = client
            .post("http://127.0.0.1/v1/chat/completions")
            .body(vec![0; MIN_BYTES])
            .build()
            .unwrap();
        assert!(Opening::eligible(&request));

        let mut tracked = opening.track(request);
        assert_eq!(
            tracked.headers()[header::CONTENT_LENGTH],
            MIN_BYTES.to_string().as_str()
        );
        let body = tracked.body_mut().as_mut().unwrap();
        assert!(body.as_bytes().is_none());
        assert_eq!(
            body.frame()
                .await
                .unwrap()
                .unwrap()
                .into_data()
                .unwrap()
                .len(),
            CHUNK_BYTES
        );
        assert_eq!(opening.deadline(), base);
        tokio::time::sleep(Duration::from_millis(1)).await;
        assert_eq!(
            body.frame()
                .await
                .unwrap()
                .unwrap()
                .into_data()
                .unwrap()
                .len(),
            CHUNK_BYTES
        );
        assert!(opening.deadline() > base);
    }
}
