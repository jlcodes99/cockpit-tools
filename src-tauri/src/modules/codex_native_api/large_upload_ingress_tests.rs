use super::*;
use std::{
    io::Write,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::sync::watch;

fn signal() -> (watch::Sender<bool>, StopSignal) {
    let (tx, rx) = watch::channel(false);
    (tx, StopSignal(rx))
}

fn compressed(encoding: &str, data: &[u8]) -> Vec<u8> {
    use flate2::{
        write::{GzEncoder, ZlibEncoder},
        Compression,
    };
    match encoding {
        "gzip" => {
            let mut e = GzEncoder::new(Vec::new(), Compression::fast());
            e.write_all(data).unwrap();
            e.finish().unwrap()
        }
        "deflate" => {
            let mut e = ZlibEncoder::new(Vec::new(), Compression::fast());
            e.write_all(data).unwrap();
            e.finish().unwrap()
        }
        "br" => {
            let mut out = Vec::new();
            {
                let mut writer = brotli::CompressorWriter::new(&mut out, 4096, 1, 20);
                writer.write_all(data).unwrap();
            }
            out
        }
        "zstd" => zstd::stream::encode_all(data, 1).unwrap(),
        _ => unreachable!(),
    }
}

async fn unpack(body: Body, enc: &[&str], limit: usize) -> Result<Vec<u8>, ServiceError> {
    let names: Vec<_> = enc.iter().map(|e| e.to_string()).collect();
    let mut source = decoded(body, &names, limit);
    let (_tx, stop) = signal();
    let mut out = Vec::new();
    let by = Instant::now() + Duration::from_secs(5);
    if !collect(
        &mut source,
        &mut out,
        Some(1024),
        stop.clone(),
        by,
        Deadline::NONE,
    )
    .await?
    {
        collect(&mut source, &mut out, None, stop, by, Deadline::NONE).await?;
    }
    Ok(out)
}

#[tokio::test]
async fn threshold_stops_polling_before_tail_and_resumes_exactly_once() {
    let polls = Arc::new(AtomicUsize::new(0));
    let n = polls.clone();
    let mut source = stream::iter([&b"ab"[..], b"cd", b"ef", b"gh"])
        .map(move |b| {
            n.fetch_add(1, Ordering::SeqCst);
            Ok(Bytes::from_static(b))
        })
        .boxed();
    let (_tx, stop) = signal();
    let mut out = Vec::new();
    let by = Instant::now() + Duration::from_secs(2);
    assert!(!collect(
        &mut source,
        &mut out,
        Some(4),
        stop.clone(),
        by,
        Deadline::NONE
    )
    .await
    .unwrap());
    assert_eq!(polls.load(Ordering::SeqCst), 2);
    assert_eq!(out, b"abcd");
    assert!(
        collect(&mut source, &mut out, None, stop, by, Deadline::NONE)
            .await
            .unwrap()
    );
    assert_eq!(polls.load(Ordering::SeqCst), 4);
    assert_eq!(out, b"abcdefgh");
}

#[tokio::test]
async fn compressed_prefix_resume_members_and_layer_order_are_lossless() {
    let data = b"abcd-0123".repeat(30_000);
    for enc in ["gzip", "zstd", "br", "deflate"] {
        let buf = compressed(enc, &data);
        let pieces: Vec<_> = buf
            .chunks(19)
            .map(|p| Ok::<_, io::Error>(Bytes::copy_from_slice(p)))
            .collect();
        let wire = Body::from_stream(stream::iter(pieces));
        assert_eq!(unpack(wire, &[enc], data.len()).await.unwrap(), data);
        if matches!(enc, "gzip" | "zstd") {
            let mut wire = compressed(enc, &data[..1234]);
            wire.extend_from_slice(&compressed(enc, &data[1234..]));
            assert_eq!(
                unpack(Body::from(wire), &[enc], data.len()).await.unwrap(),
                data
            );
        }
    }
    let wire = compressed("zstd", &compressed("gzip", &data));
    assert_eq!(
        unpack(Body::from(wire), &["gzip", "zstd"], data.len())
            .await
            .unwrap(),
        data
    );
}

#[tokio::test]
async fn actual_wire_intermediate_and_decoded_size_limits_are_enforced() {
    let err = unpack(Body::from(vec![0u8; 1025]), &[], 1024)
        .await
        .unwrap_err();
    assert_eq!((err.status, err.code), (413, "request_too_large"));
    let data = vec![b'x'; 500_001];
    for enc in ["gzip", "zstd", "br", "deflate"] {
        let wire = compressed(enc, &data);
        let err = unpack(Body::from(wire), &[enc], data.len() - 1)
            .await
            .unwrap_err();
        assert_eq!((err.status, err.code), (413, "request_too_large"));
    }
    // The final JSON and wire are small, but the intermediate layer isn't.
    let mut inner = compressed("deflate", b"{}");
    inner.resize(100_000, 0);
    let wire = compressed("gzip", &inner);
    assert!(wire.len() < 2048);
    let err = unpack(Body::from(wire), &["deflate", "gzip"], 2048)
        .await
        .unwrap_err();
    assert_eq!(err.status, 413);
}

#[tokio::test]
async fn broken_compression_and_interrupted_transport_are_distinct() {
    let mut wire = compressed("gzip", &vec![b'z'; 230_000]);
    wire.pop();
    let err = unpack(Body::from(wire), &["gzip"], usize::MAX)
        .await
        .unwrap_err();
    assert_eq!((err.status, err.code), (400, "invalid_compressed_body"));
    for enc in [vec![], vec!["gzip"]] {
        let wire = Body::from_stream(stream::once(async {
            Err::<Bytes, _>(io::Error::from(io::ErrorKind::ConnectionReset))
        }));
        let err = unpack(wire, &enc, usize::MAX).await.unwrap_err();
        assert_eq!((err.status, err.code), (400, "request_body_read_error"));
    }
}

#[tokio::test(start_paused = true)]
async fn body_read_timeout_total_deadline_and_stop_are_distinct() {
    let (tx, stop) = signal();
    let mut source = stream::pending().boxed();
    let mut out = Vec::new();
    let sec = Duration::from_secs(1);
    let by = Instant::now() + sec * 10;
    let err = collect(
        &mut source,
        &mut out,
        None,
        stop.clone(),
        by,
        Deadline::after(sec),
    )
    .await
    .unwrap_err();
    assert_eq!(err.code, "upstream_total_timeout");
    assert!(err.upstream_not_sent);
    let err = collect(
        &mut source,
        &mut out,
        Some(20),
        stop.clone(),
        by,
        Deadline::NONE,
    )
    .await
    .unwrap_err();
    assert_eq!((err.status, err.code), (408, "request_body_timeout"));
    tx.send(true).unwrap();
    let err = collect(
        &mut source,
        &mut out,
        None,
        stop,
        Instant::now() + sec,
        Deadline::NONE,
    )
    .await
    .unwrap_err();
    assert_eq!(err.code, "service_stopping");
}
