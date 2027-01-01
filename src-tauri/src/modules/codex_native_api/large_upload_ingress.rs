//! Read a bounded prefix before admission. While queued, stop polling the
//! HTTP body (and decoder) so TCP backpressure keeps the tail at the sender.
use super::super::{
    contract::ServiceError,
    deadline::Deadline,
    http,
    lifecycle::{stopping_error, RequestTracker, StopSignal},
    request_body, retry,
    server::AppState,
};
use super::{Upload, MIB};
use axum::{
    body::{Body, Bytes, HttpBody},
    http::{header, HeaderMap},
};
use futures_util::{stream, stream::BoxStream, StreamExt, TryStreamExt};
use std::io;
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    time::Instant,
};
use tokio_util::io::StreamReader;

type Chunks = BoxStream<'static, io::Result<Bytes>>;
type Reader = StreamReader<Chunks, Bytes>;
const BLOCK: usize = 64 * 1024;

pub(in super::super) async fn read(
    state: &AppState,
    tracker: &mut RequestTracker,
    body: Body,
    headers: &HeaderMap,
) -> Result<Vec<u8>, ServiceError> {
    let exact = body.size_hint().exact();
    // No lock or decoder wrapper on the common small, plain HTTP path.
    if !headers.contains_key(header::CONTENT_ENCODING) && exact.is_some_and(|n| n < 8 * MIB) {
        return http::read_buffered(state, body, headers).await;
    }
    let Some(settings) = state.large_uploads.enabled_settings() else {
        return http::read_buffered(state, body, headers).await;
    };
    let limit = state.options.max_body_bytes;
    let encodings = http::content_encodings(headers)?;
    if encodings.is_empty() && exact.is_some_and(|n| n < settings.threshold()) {
        return http::read_buffered(state, body, headers).await;
    }
    // Keep the original iterative decoder for exceptionally deep stacks.
    // Avoid building a recursively polled stream of arbitrary depth.
    if encodings.len() > 8 {
        let bytes = http::read_buffered(state, body, headers).await?;
        if bytes.len() as u64 >= settings.threshold() {
            Upload::begin(state, tracker, settings, bytes.len() as u64).await?;
            if let Some(upload) = tracker.large_upload.as_mut() {
                upload.received(&state.large_uploads, bytes.len() as u64);
            }
        }
        return Ok(bytes);
    }
    let mut source = decoded(body, &encodings, limit);
    let mut bytes = Vec::new();
    let read_by = Instant::now() + state.options.body_timeout();
    let threshold = settings.threshold() as usize;
    let complete = collect(
        &mut source,
        &mut bytes,
        Some(threshold),
        state.stop.clone(),
        read_by,
        Deadline::NONE,
    )
    .await?;
    if complete {
        return Ok(bytes);
    }

    // Charge the actual retained allocation, not the declared Content-Length.
    // The same preparation lease covers the remainder, JSON and routing.
    let left = read_by.saturating_duration_since(Instant::now());
    let total = match Upload::begin(state, tracker, settings, bytes.capacity() as u64).await {
        Ok(total) => total,
        Err(error) => {
            drop(bytes);
            if encodings.is_empty() && matches!(error.code, "large_upload_queue_timeout" | "large_upload_queue_full") {
                if let Some(d) = &mut tracker.delivery { d.enter(super::super::delivery::Stage::Rejecting); }
                super::super::delivery::discard_rejected_tail(source, state.stop.clone()).await;
            }
            return Err(error);
        }
    };
    collect(
        &mut source,
        &mut bytes,
        None,
        state.stop.clone(),
        Instant::now() + left,
        total,
    )
    .await?;
    if let Some(upload) = tracker.large_upload.as_mut() {
        // Send/retry waiters already own the complete request.
        upload.received(&state.large_uploads, bytes.len() as u64);
    }
    Ok(bytes)
}

// Read and queue time are distinct budgets. A shorter total timeout and
// service shutdown remain effective while receiving the rest of the body.
async fn collect(
    source: &mut Chunks,
    bytes: &mut Vec<u8>,
    prefix: Option<usize>,
    mut stop: StopSignal,
    read_by: Instant,
    total: Deadline,
) -> Result<bool, ServiceError> {
    let until = total.cap(read_by);
    let timeout = || {
        if until >= total {
            retry::total_timeout().with_upstream_not_sent(true)
        } else {
            ServiceError::new(
                408,
                "request_body_timeout",
                "Timed out reading request body",
            )
        }
    };
    let read = async {
        let mut next_yield = bytes.len().saturating_add(MIB as usize);
        while let Some(chunk) = source.next().await {
            let chunk = chunk.map_err(read_error)?;
            // Grow only for actual data. Do not double past the prefix just
            // before waiting, or preallocate an untrusted Content-Length.
            let needed = bytes.len().saturating_add(chunk.len());
            if needed > bytes.capacity() {
                let target = bytes
                    .capacity()
                    .saturating_mul(2)
                    .min(prefix.unwrap_or(usize::MAX))
                    .max(needed);
                bytes.try_reserve_exact(target - bytes.len()).map_err(|_| {
                    ServiceError::new(
                        503,
                        "request_buffer_unavailable",
                        "Insufficient memory to receive request",
                    )
                    .with_upstream_not_sent(true)
                })?;
            }
            bytes.extend_from_slice(&chunk);
            if prefix.is_some_and(|n| bytes.len() >= n) {
                return Ok(false);
            }
            if bytes.len() >= next_yield {
                next_yield = bytes.len().saturating_add(MIB as usize);
                tokio::task::yield_now().await;
                if Instant::now() >= until {
                    return Err(timeout());
                }
            }
        }
        Ok(true)
    };
    if Instant::now() >= until {
        return Err(timeout());
    }
    tokio::select! {
        biased;
        _ = stop.wait() => Err(stopping_error()),
        result = tokio::time::timeout_at(until, read) => result.map_err(|_| timeout())?,
    }
}

fn read_error(err: io::Error) -> ServiceError {
    if err.kind() == io::ErrorKind::FileTooLarge {
        return ServiceError::new(
            413,
            "request_too_large",
            "Decompressed request exceeds the configured size limit",
        );
    }
    if let Some(error) = err
        .into_inner()
        .and_then(|e| e.downcast::<axum::Error>().ok())
    {
        return request_body::read_error(*error);
    }
    ServiceError::new(
        400,
        "invalid_compressed_body",
        "Invalid compressed request body",
    )
}

fn decoded(body: Body, encodings: &[String], limit: usize) -> Chunks {
    use async_compression::tokio::bufread::{BrotliDecoder, GzipDecoder, ZlibDecoder, ZstdDecoder};
    let mut chunks = Body::new(http_body_util::Limited::new(body, limit))
        .into_data_stream()
        .map_err(io::Error::other)
        .boxed();
    for encoding in encodings.iter().rev() {
        let reader = StreamReader::new(chunks);
        chunks = match encoding.as_str() {
            "gzip" => {
                let mut d = GzipDecoder::new(reader);
                d.multiple_members(true);
                layer(d, GzipDecoder::into_inner, limit)
            }
            "zstd" => {
                let mut d = ZstdDecoder::new(reader);
                d.multiple_members(true);
                layer(d, ZstdDecoder::into_inner, limit)
            }
            "deflate" => layer(ZlibDecoder::new(reader), ZlibDecoder::into_inner, limit),
            "br" => layer(BrotliDecoder::new(reader), BrotliDecoder::into_inner, limit),
            _ => unreachable!("validated by content_encodings"),
        };
    }
    chunks
}

fn layer<D: AsyncRead + Send + Unpin + 'static>(
    decoder: D,
    into_inner: fn(D) -> Reader,
    limit: usize,
) -> Chunks {
    stream::try_unfold((decoder, limit), move |(mut decoder, left)| async move {
        let mut block = vec![0; BLOCK.min(left.saturating_add(1))];
        let n = decoder.read(&mut block).await?;
        if n > left {
            return Err(io::Error::from(io::ErrorKind::FileTooLarge));
        }
        if n == 0 {
            // A codec may stop at its end marker. Still enforce size limits
            // and report transport failures on the remaining source.
            tokio::io::copy(&mut into_inner(decoder), &mut tokio::io::sink()).await?;
            return Ok(None);
        }
        block.truncate(n);
        Ok(Some((Bytes::from(block), (decoder, left - n))))
    })
    .boxed()
}

#[cfg(test)]
#[path = "large_upload_ingress_tests.rs"]
mod tests;
