//! A batch pins its own Arcs. Only the verified current.json pointer publishes a version.
use super::{now, tokenizer::TokenizerBank, FingerprintDataStatus};
use crate::modules::dubias_core::Detector;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::{Mutex, OnceCell, RwLock};

const SOURCE: &str = "https://lm.ikale.io/data/";
const TTL: i64 = 86_400_000;
const MB: usize = 1024 * 1024;
const BIN: &str = "shared_detector.bin";
const BANK: &str = "tokenizer_bank.json";
const UNAVAILABLE: &str = "pelican.error.fingerprintDataUnavailable";

#[derive(Clone, Serialize, Deserialize)]
struct Current {
    detector_sha256: String,
    built_at: String,
    model_count: usize,
    sample_count: usize,
    last_checked_at: i64,
    source_url: String,
    tokenizer_sha256: Option<String>,
    tokenizer_class_count: Option<usize>,
}
#[derive(Clone)]
pub(super) struct Reference {
    pub detector: Arc<Detector>,
    pub sha: String,
    pub bank: Option<Arc<TokenizerBank>>,
}
#[derive(Default)]
struct State {
    loaded: Option<(Current, Reference)>,
    error: Option<String>,
}
impl State {
    fn status(&self) -> FingerprintDataStatus {
        let record = self.loaded.as_ref().map(|(c, _)| c);
        let last = record.map(|c| c.last_checked_at);
        FingerprintDataStatus {
            ready: record.is_some(),
            detector_sha256: record.map(|c| c.detector_sha256.clone()),
            built_at: record.map(|c| c.built_at.clone()),
            model_count: record.map(|c| c.model_count),
            sample_count: record.map(|c| c.sample_count),
            tokenizer_ready: self.loaded.as_ref().is_some_and(|(_, r)| r.bank.is_some()),
            tokenizer_class_count: record.and_then(|c| c.tokenizer_class_count),
            last_checked_at: last,
            stale: last.is_none_or(|t| !(0..TTL).contains(&now().saturating_sub(t))),
            source_url: SOURCE.into(),
            error: self.error.clone(),
        }
    }
}
static STATE: OnceCell<RwLock<State>> = OnceCell::const_new();
static DOWNLOAD: Mutex<()> = Mutex::const_new(());
fn root() -> Result<PathBuf, String> {
    Ok(crate::modules::account::get_data_dir()?
        .join("cache")
        .join("dubias"))
}
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn valid_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|x| x.is_ascii_hexdigit())
}
fn io(e: std::io::Error) -> String {
    e.to_string()
}
fn read(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = vec![];
    fs::File::open(path)
        .map_err(io)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() > limit {
        return Err("Cached data too large".into());
    }
    Ok(bytes)
}

#[derive(Deserialize)]
struct Parts {
    parts: Vec<String>,
    bytes: usize,
    sha256: Option<String>,
}
impl Parts {
    fn parse(manifest: &Value, name: &str) -> Result<Self, String> {
        let entry: Self =
            serde_json::from_value(manifest[name].clone()).map_err(|e| e.to_string())?;
        if entry.parts.is_empty()
            || entry.parts.len() > 32
            || entry.bytes == 0
            || entry.bytes > if name == BIN { 32 * MB } else { 2 * MB }
            || (name == BIN && entry.sha256.is_none())
            || entry.sha256.as_deref().is_some_and(|s| !valid_hash(s))
        {
            return Err("Invalid Dubias manifest".into());
        }
        for (i, part) in entry.parts.iter().enumerate() {
            let hash = part
                .strip_prefix(name)
                .and_then(|s| s.strip_prefix('.'))
                .and_then(|s| s.strip_suffix(&format!(".{i}.zst")))
                .ok_or("Invalid chunk name")?;
            if hash.len() != 16
                || !hash.bytes().all(|c| c.is_ascii_hexdigit())
                || !entry.parts[0].starts_with(&format!("{name}.{hash}."))
            {
                return Err("Unsafe Dubias chunk".into());
            }
        }
        Ok(entry)
    }
    fn unpack(&self, bytes: &[u8], limit: usize) -> Result<Vec<u8>, String> {
        // manifest.json includes the first 16 hex digits of the compressed content hash.
        if self.bytes != bytes.len()
            || !self.parts[0].ends_with(&format!(".{}.0.zst", &sha(bytes)[..16]))
        {
            return Err("Dubias download checksum mismatch".into());
        }
        let mut decoder = zstd::stream::read::Decoder::new(bytes).map_err(io)?;
        decoder.window_log_max(26).map_err(io)?;
        let mut content = vec![];
        decoder
            .take(limit as u64 + 1)
            .read_to_end(&mut content)
            .map_err(io)?;
        if content.len() > limit || self.sha256.as_ref().is_some_and(|s| *s != sha(&content)) {
            return Err("Dubias decompressed size or SHA-256 mismatch".into());
        }
        Ok(content)
    }
}
fn parse_bundle(bundle: &[u8]) -> Result<Parts, String> {
    let value: Value = serde_json::from_slice(bundle).map_err(|e| e.to_string())?;
    if value["schema"] != "lmfpd-data-v1"
        || value["detector_schema"] != "shared-detector-v2"
        || !matches!(
            value.get("rerank_version").map(Value::as_u64),
            None | Some(Some(1 | 2))
        )
        || !value["models"]
            .as_array()
            .is_some_and(|m| (2..=1024).contains(&m.len()))
    {
        return Err("Incompatible Dubias bundle".into());
    }
    Parts::parse(&value["files"], BIN)
}
fn restore(dir: &Path) -> Result<State, String> {
    let file = dir.join("current.json");
    if !file.try_exists().map_err(io)? {
        return Ok(State::default());
    }
    let mut meta: Current =
        serde_json::from_slice(&read(&file, 16384)?).map_err(|e| e.to_string())?;
    let hash = meta.detector_sha256.clone();
    if !valid_hash(&hash) {
        return Err("Invalid detector digest".into());
    }
    let version = dir.join("versions").join(&hash);
    let bundle = read(&version.join("bundle.json"), MB)?;
    let bin = read(&version.join(BIN), 64 * MB)?;
    if parse_bundle(&bundle)?.sha256.as_ref() != Some(&hash) || sha(&bin) != hash {
        return Err("Invalid cached detector checksum".into());
    }
    let detector = Arc::new(Detector::from_bytes(&bundle, &bin).map_err(|e| e.to_string())?);
    if detector.built_at() != meta.built_at
        || detector.sample_count() != meta.sample_count
        || detector.model_count() != meta.model_count
    {
        return Err("Invalid cached metadata".into());
    }
    let mut error = None;
    let bank = meta.tokenizer_sha256.as_ref().and_then(|digest| {
        if !valid_hash(digest) {
            return None;
        }
        let bytes = read(
            &dir.join("tokenizer").join(format!("{digest}.json")),
            4 * MB,
        )
        .ok()?;
        if sha(&bytes) != *digest {
            return None;
        }
        TokenizerBank::parse(&bytes).ok().map(Arc::new)
    });
    if bank.is_none() && meta.tokenizer_sha256.take().is_some() {
        error = Some("Invalid cached tokenizer bank".into());
    }
    meta.tokenizer_class_count = bank.as_ref().map(|b| b.class_count());
    Ok(State {
        loaded: Some((
            meta,
            Reference {
                sha: hash,
                detector,
                bank,
            },
        )),
        error,
    })
}

async fn state() -> Result<&'static RwLock<State>, String> {
    STATE
        .get_or_try_init(|| async {
            let dir = root()?;
            let loaded = tokio::task::spawn_blocking(move || restore(&dir))
                .await
                .map_err(|e| e.to_string())?;
            Ok(RwLock::new(loaded.unwrap_or_else(|e| State {
                loaded: None,
                error: Some(e),
            })))
        })
        .await
}
async fn fetch(client: &reqwest::Client, name: &str, limit: usize) -> Result<Vec<u8>, String> {
    let mut response = client
        .get(format!("{SOURCE}{name}"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.without_url().to_string())?;
    let mut buf = vec![];
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| e.without_url().to_string())?
    {
        if buf.len() + chunk.len() > limit {
            return Err("Dubias download too large".into());
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}
async fn download(client: &reqwest::Client, parts: Parts, limit: usize) -> Result<Vec<u8>, String> {
    let mut data = Vec::with_capacity(parts.bytes);
    for name in &parts.parts {
        data.extend(fetch(client, &format!("chunks/{name}"), parts.bytes - data.len()).await?);
    }
    tokio::task::spawn_blocking(move || parts.unpack(&data, limit))
        .await
        .map_err(|e| e.to_string())?
}

fn atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or("Invalid cache path")?).map_err(io)?;
    temp.write_all(bytes).map_err(io)?;
    temp.as_file().sync_all().map_err(io)?;
    temp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
fn install_detector(dir: &Path, bundle: &[u8], bin: &[u8]) -> Result<Reference, String> {
    let hash = sha(bin);
    if parse_bundle(bundle)?.sha256.as_ref() != Some(&hash) {
        return Err("Detector SHA-256 mismatch".into());
    }
    let detector = Arc::new(Detector::from_bytes(bundle, bin).map_err(|e| e.to_string())?);
    let versions = dir.join("versions");
    fs::create_dir_all(&versions).map_err(io)?;
    let version = versions.join(&hash);
    if !version.exists() {
        let temp = tempfile::tempdir_in(&versions).map_err(io)?;
        atomic(&temp.path().join("bundle.json"), bundle)?;
        atomic(&temp.path().join(BIN), bin)?;
        fs::rename(temp.path(), &version).map_err(io)?;
    } else {
        // Repair a corrupt copy under the same digest without removing a live directory.
        if read(&version.join(BIN), 64 * MB).as_deref() != Ok(bin) {
            atomic(&version.join(BIN), bin)?;
        }
        if read(&version.join("bundle.json"), MB).as_deref() != Ok(bundle) {
            atomic(&version.join("bundle.json"), bundle)?;
        }
    }
    Ok(Reference {
        detector,
        sha: hash,
        bank: None,
    })
}
async fn update(old: Option<(Current, Reference)>) -> Result<State, String> {
    let dir = root()?;
    let client = crate::utils::http::platform_client_builder("codex")?
        .user_agent(concat!(
            "Cockpit-Tools/",
            env!("CARGO_PKG_VERSION"),
            " (Dubias)"
        ))
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let bundle = fetch(&client, "bundle.json", MB).await?;
    let parts = parse_bundle(&bundle)?;
    let bin = download(&client, parts, 64 * MB).await?;
    let path = dir.clone();
    let mut data = tokio::task::spawn_blocking(move || install_detector(&path, &bundle, &bin))
        .await
        .map_err(|e| e.to_string())??;
    let tokenizer = async {
        let manifest: Value = serde_json::from_slice(&fetch(&client, "manifest.json", MB).await?)
            .map_err(|e| e.to_string())?;
        let bytes = download(&client, Parts::parse(&manifest, BANK)?, 4 * MB).await?;
        let folder = dir.join("tokenizer");
        tokio::task::spawn_blocking(move || {
            let digest = sha(&bytes);
            let bank = TokenizerBank::parse(&bytes)?;
            fs::create_dir_all(&folder).map_err(io)?;
            atomic(&folder.join(format!("{digest}.json")), &bytes)?;
            Ok::<_, String>((digest, Arc::new(bank)))
        })
        .await
        .map_err(|e| e.to_string())?
    }
    .await;
    let mut error = None;
    let digest = match tokenizer {
        Ok((hash, bank)) => {
            data.bank = Some(bank);
            Some(hash)
        }
        Err(e) => {
            error = Some(e);
            old.and_then(|(c, r)| {
                data.bank = r.bank;
                c.tokenizer_sha256
            })
        }
    };
    let meta = Current {
        detector_sha256: data.sha.clone(),
        built_at: data.detector.built_at().into(),
        model_count: data.detector.model_count(),
        sample_count: data.detector.sample_count(),
        last_checked_at: now(),
        source_url: SOURCE.into(),
        tokenizer_sha256: digest,
        tokenizer_class_count: data.bank.as_ref().map(|b| b.class_count()),
    };
    let json = serde_json::to_vec(&meta).map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || atomic(&dir.join("current.json"), &json))
        .await
        .map_err(|e| e.to_string())??;
    Ok(State {
        loaded: Some((meta, data)),
        error,
    })
}

pub async fn data_status() -> Result<FingerprintDataStatus, String> {
    Ok(state().await?.read().await.status())
}
pub async fn data_refresh(force: bool) -> Result<FingerprintDataStatus, String> {
    let _guard = DOWNLOAD.lock().await;
    let state = state().await?;
    let status = state.read().await.status();
    if !force && !status.stale && status.tokenizer_ready {
        return Ok(status);
    }
    let old = state.read().await.loaded.clone();
    match update(old).await {
        Ok(new) => *state.write().await = new,
        Err(e) => state.write().await.error = Some(e),
    }
    Ok(state.read().await.status())
}
pub(super) async fn pin(tokenizer: bool) -> Result<Reference, String> {
    let cache = state().await.map_err(|_| UNAVAILABLE)?;
    let status = cache.read().await.status();
    if !status.ready || (tokenizer && !status.tokenizer_ready) {
        data_refresh(false).await.map_err(|_| UNAVAILABLE)?;
    } else if status.stale {
        tokio::spawn(async {
            let _ = data_refresh(false).await;
        });
    }
    cache
        .read()
        .await
        .loaded
        .as_ref()
        .map(|(_, r)| r.clone())
        .filter(|r| !tokenizer || r.bank.is_some())
        .ok_or_else(|| UNAVAILABLE.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_paths_and_bombs() {
        for part in [
            "../bad",
            "/absolute",
            "..\\x",
            "tokenizer_bank.json.0000000000000000.1.zst",
        ] {
            assert!(Parts::parse(
                &serde_json::json!({(BANK):{"parts":[part],"bytes":1}}),
                BANK
            )
            .is_err());
        }
        let bytes = zstd::stream::encode_all(&[0u8; 129][..], 1).unwrap();
        let parts = Parts {
            parts: vec![format!("{BANK}.{}.0.zst", &sha(&bytes)[..16])],
            bytes: bytes.len(),
            sha256: None,
        };
        assert!(parts.unpack(&bytes, 128).is_err());
        assert_eq!(parts.unpack(&bytes, 129).unwrap().len(), 129);
    }

    #[test]
    #[ignore = "requires DUBIAS_DATA with downloaded chunks"]
    fn published_cache_roundtrip() {
        let dir = PathBuf::from(std::env::var_os("DUBIAS_DATA").unwrap());
        let scratch = tempfile::tempdir_in(&dir).unwrap();
        let dst = scratch.path();
        let bundle = read(&dir.join("bundle.json"), MB).unwrap();
        let unpack = |p: Parts| {
            let data: Vec<u8> = p
                .parts
                .iter()
                .flat_map(|name| fs::read(dir.join(name)).unwrap())
                .collect();
            p.unpack(&data, 64 * MB).unwrap()
        };
        let bin = unpack(parse_bundle(&bundle).unwrap());
        let data = install_detector(dst, &bundle, &bin).unwrap();
        let manifest =
            serde_json::from_slice(&read(&dir.join("manifest.json"), MB).unwrap()).unwrap();
        let bank = unpack(Parts::parse(&manifest, BANK).unwrap());
        let digest = sha(&bank);
        fs::create_dir(dst.join("tokenizer")).unwrap();
        atomic(&dst.join("tokenizer").join(format!("{digest}.json")), &bank).unwrap();
        let meta = Current {
            detector_sha256: data.sha,
            built_at: data.detector.built_at().into(),
            model_count: data.detector.model_count(),
            sample_count: data.detector.sample_count(),
            last_checked_at: now(),
            source_url: SOURCE.into(),
            tokenizer_sha256: Some(digest),
            tokenizer_class_count: Some(62),
        };
        atomic(
            &dst.join("current.json"),
            &serde_json::to_vec(&meta).unwrap(),
        )
        .unwrap();
        assert!(install_detector(dst, &bundle, b"corrupt").is_err());
        let status = restore(dst).unwrap().status();
        assert!(status.ready && status.tokenizer_ready && !status.stale);
    }
}
