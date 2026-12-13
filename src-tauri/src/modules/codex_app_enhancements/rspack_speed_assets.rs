use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_HEADER: u32 = 32 * 1024 * 1024;
const MAX_SOURCE: u64 = 24 * 1024 * 1024;
const MAX_CACHE: u64 = 128 * 1024;
const CACHE_DIR: &str = "cache/codex-rspack-v1";

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Assets {
    pub(super) entry_scripts: Vec<String>,
    pub(super) hosts: Vec<String>,
    pub(super) menus: Vec<String>,
    pub(super) live_targets: Vec<String>,
    pub(super) model_queries: Vec<String>,
    pub(super) predictions: Vec<String>,
}

struct CachedArchive {
    path: PathBuf,
    modified: SystemTime,
    len: u64,
    assets: OnceLock<Option<Arc<Assets>>>,
}

static CACHE: Mutex<Option<Arc<CachedArchive>>> = Mutex::new(None);

impl CachedArchive {
    // A slow scan of an older build can never replace a newer build's snapshot.
    fn cache_path(&self, root: &Path) -> Option<PathBuf> {
        let key = Sha256::new()
            .chain_update(self.path.as_os_str().as_encoded_bytes())
            .chain_update(self.len.to_le_bytes())
            .chain_update(
                self.modified
                    .duration_since(UNIX_EPOCH)
                    .ok()?
                    .as_nanos()
                    .to_le_bytes(),
            )
            .finalize();
        Some(root.join(CACHE_DIR).join(format!("{key:x}.json")))
    }

    fn load(&self, cache: Option<&Path>) -> Option<Assets> {
        if let Some(assets) = cache.and_then(read_cache) {
            return Some(assets);
        }
        let assets = scan(&self.path)?;
        let current = fs::metadata(&self.path).ok()?;
        if current.len() != self.len || current.modified().ok()? != self.modified {
            return None;
        }
        if let Some(path) = cache {
            if let Ok(bytes) = serde_json::to_vec(&assets) {
                if bytes.len() <= MAX_CACHE as usize {
                    if let Err(error) =
                        crate::modules::atomic_write::write_bytes_atomic(path, &bytes)
                    {
                        crate::modules::logger::log_warn(&format!(
                            "[Codex enhancements] asset cache write failed: {error}"
                        ));
                    }
                }
            }
        }
        Some(assets)
    }
}

fn read_cache(path: &Path) -> Option<Assets> {
    let file = File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_CACHE {
        return None;
    }
    let assets: Assets = serde_json::from_reader(file.take(MAX_CACHE)).ok()?;
    let chunks = [
        &assets.entry_scripts,
        &assets.hosts,
        &assets.menus,
        &assets.model_queries,
        &assets.predictions,
    ];
    if assets.entry_scripts.is_empty()
        || !chunks.into_iter().flatten().all(|name| is_chunk_name(name))
        || !assets.live_targets.iter().all(|id| {
            (1..=64).contains(&id.len())
                && id
                    .bytes()
                    .all(|ch| ch.is_ascii_alphanumeric() || b"_$+/-".contains(&ch))
        })
    {
        return None;
    }
    Some(assets)
}

pub(super) fn for_client() -> Option<Arc<Assets>> {
    let configured = crate::modules::config::get_user_config().codex_app_path;
    // Launch preparation already resolves the configured executable. The
    // read-only detector also handles profiles started before it was saved.
    let path = archive_for_path(Path::new(configured.trim())).or_else(|| {
        crate::modules::process::detect_codex_exec_path().and_then(|path| archive_for_path(&path))
    })?;
    let metadata = fs::metadata(&path).ok()?;
    let modified = metadata.modified().ok()?;
    let len = metadata.len();
    let archive = {
        let mut cache = CACHE.lock().ok()?;
        if cache.as_ref().is_none_or(|previous| {
            previous.path != path || previous.modified != modified || previous.len != len
        }) {
            *cache = Some(Arc::new(CachedArchive {
                path,
                modified,
                len,
                assets: OnceLock::new(),
            }));
        }
        cache.as_ref()?.clone()
    };
    // Launch prewarming and profile workers share one scan, outside the global lock.
    archive
        .assets
        .get_or_init(|| {
            let cache = crate::modules::config::get_data_dir()
                .ok()
                .and_then(|root| archive.cache_path(&root));
            archive.load(cache.as_deref()).map(Arc::new)
        })
        .clone()
}

fn archive_for_path(path: &Path) -> Option<PathBuf> {
    let path = fs::canonicalize(path).ok()?;
    // macOS app bundles expose Contents/Resources, while Windows and Linux
    // keep a resources directory next to the Electron executable.
    path.ancestors().take(3).find_map(|directory| {
        [
            directory.join("Contents/Resources/webview.asar"),
            directory.join("Resources/webview.asar"),
            directory.join("resources/webview.asar"),
            directory.join("Contents/Resources/app.asar"),
            directory.join("Resources/app.asar"),
            directory.join("resources/app.asar"),
        ]
        .into_iter()
        .find(|archive| archive.is_file())
    })
}

// Match the closest preceding three-argument factory in one pass. A chunk
// can contain multiple factories, and several routes may bundle the same one.
// IDs only narrow the search: the live renderer verifies the actual functions.
fn collect_live_targets(source: &str, targets: &mut Vec<String>) {
    static FACTORY_OR_MARKER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r#"(?x-u)
            [,{] \s* ["']? ([a-zA-Z0-9_$+/-]{1,64}) ["']? \s*
            (?:: \s* \(? \s* function \s*)?
            \( \s* [\w$]+ \s*, \s* [\w$]+ \s*, \s* [\w$]+ \s* \) \s* \{
            | serviceTierForRequest: | availableOptions\.length>1
        "#,
        )
        .expect("valid Rspack factory matcher")
    });
    let mut current = None;
    for hit in FACTORY_OR_MARKER.captures_iter(source) {
        if let Some(id) = hit.get(1) {
            current = Some(id.as_str());
        } else if let Some(id) = current.take() {
            if !targets.iter().any(|existing| existing == id) {
                targets.push(id.to_owned());
            }
        }
    }
}

pub(super) fn scan(path: &Path) -> Option<Assets> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut prefix = [0; 16];
    file.read_exact(&mut prefix).ok()?;
    let word = |start| u32::from_le_bytes(prefix[start..start + 4].try_into().unwrap());
    let header_size = word(4);
    let payload_size = word(8);
    let json_size = word(12);
    let data_start = 8 + u64::from(header_size);
    if word(0) != 4
        || header_size > MAX_HEADER
        || payload_size.checked_add(4)? != header_size
        || json_size.checked_add(4)? > payload_size
        || data_start > len
    {
        return None;
    }
    let mut header = vec![0; json_size as usize];
    file.read_exact(&mut header).ok()?;
    let index: Value = serde_json::from_slice(&header).ok()?;
    let webview = index.pointer("/files/webview/files")?;
    let index_html = &webview["index.html"];
    let (start, size) = packed_range(index_html, data_start, len)?;
    if size > MAX_SOURCE {
        return None;
    }
    let mut buffer = vec![0; size as usize];
    file.seek(SeekFrom::Start(start)).ok()?;
    file.read_exact(&mut buffer).ok()?;
    let html = std::str::from_utf8(&buffer).ok()?;
    let script =
        regex::Regex::new(r#"<script\b[^>]*\bsrc=["'](?:\.?/)?assets/([^"'\s]+)["']"#).ok()?;
    let mut assets = Assets {
        entry_scripts: script
            .captures_iter(html)
            .map(|capture| capture[1].to_owned())
            .filter(|name| is_chunk_name(name))
            .collect(),
        ..Assets::default()
    };
    if assets.entry_scripts.is_empty() {
        return None;
    }

    let entries = webview.pointer("/assets/files/async/files")?.as_object()?;
    let mut chunks = Vec::new();
    for (name, entry) in entries {
        if !is_chunk_name(name) || entry["unpacked"].as_bool() == Some(true) {
            continue;
        }
        let (start, size) = packed_range(entry, data_start, len)?;
        if size <= MAX_SOURCE {
            chunks.push((start, size as usize, name));
        }
    }
    chunks.sort_unstable_by_key(|(start, _, _)| *start);
    for (start, size, name) in chunks {
        buffer.resize(size, 0);
        file.seek(SeekFrom::Start(start)).ok()?;
        file.read_exact(&mut buffer).ok()?;
        let Ok(source) = std::str::from_utf8(&buffer) else {
            continue;
        };
        // Cheap candidate discovery only. The renderer verifies the full
        // contracts against its live manifest before any module is replaced.
        if source.contains("4290031608") && source.contains(".cumberbatch")
            || source.contains("generationTrigger:\"catch_up\"")
                && source.contains(".appServices.cumberbatch")
        {
            assets.predictions.push(name.clone());
        }
        if source.contains("async writeServiceTier") {
            assets.hosts.push(name.clone());
        }
        if source.contains("serviceTierAccess:") {
            if source.contains("personalAccessToken") {
                assets.menus.push(name.clone());
            }
            if source.contains("serviceTierForRequest:")
                || source.contains("availableOptions.length>1")
            {
                collect_live_targets(source, &mut assets.live_targets);
            }
        }
        if source.contains("includeUltraReasoningEffort:") && source.contains("teamCatalog:") {
            assets.model_queries.push(name.clone());
        }
    }
    Some(assets)
}

fn packed_range(entry: &Value, data_start: u64, file_len: u64) -> Option<(u64, u64)> {
    let size = entry["size"].as_u64()?;
    let start = data_start.checked_add(entry["offset"].as_str()?.parse().ok()?)?;
    (start.checked_add(size)? <= file_len).then_some((start, size))
}

fn is_chunk_name(name: &str) -> bool {
    name.strip_suffix(".js")
        .and_then(|name| name.split_once('.'))
        .is_some_and(|(id, hash)| {
            !id.is_empty()
                && id.bytes().all(|b| b.is_ascii_digit())
                && !hash.is_empty()
                && hash.bytes().all(|b| b.is_ascii_hexdigit())
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn live_candidates_follow_repacked_factories_and_deduplicate_routes() {
        let mut ids = Vec::new();
        for _ in 0..2 {
            collect_live_targets(
                r#"export const modules={dummy(a,b,c){},'9-alt':(function($,x,y){return {serviceTierForRequest:x}}),"newPicker"($e,a,n){return a.availableOptions.length>1}}"#,
                &mut ids,
            );
        }
        assert_eq!(ids, ["9-alt", "newPicker"]);
    }

    #[test]
    fn finds_prediction_candidates_in_split_webview_archive() {
        let directory = tempfile::tempdir().unwrap();
        let resources = directory.path().join("resources");
        fs::create_dir(&resources).unwrap();
        let executable = directory.path().join("Codex.exe");
        fs::write(&executable, []).unwrap();
        fs::write(resources.join("app.asar"), []).unwrap();

        let html = r#"<script type="module" src="/assets/123.abc.js"></script>"#;
        let files = [
            (
                "100.a.js",
                r#"get(gate,"4290031608")&&appServices.cumberbatch"#,
            ),
            (
                "200.b.js",
                r#"let c=host.appServices.cumberbatch;return {generationTrigger:"catch_up"}"#,
            ),
            ("300.c.js", r#"get(gate,"4290031608")"#),
            (
                "400.d.js",
                r#"{menuA(a,b,c){let{serviceTierAccess:x}=a;return b.availableOptions.length>1}}"#,
            ),
            (
                "500.e.js",
                r#"{other(a,b,c){return b.availableOptions.length>1}}"#,
            ),
        ];
        let mut body = html.as_bytes().to_vec();
        let mut entries = serde_json::Map::new();
        for (name, source) in files {
            entries.insert(
                name.into(),
                json!({"offset":body.len().to_string(),"size":source.len()}),
            );
            body.extend(source.as_bytes());
        }
        let header = json!({"files":{"webview":{"files":{
            "index.html":{"offset":"0","size":html.len()},
            "assets":{"files":{"async":{"files":entries}}}
        }}}})
        .to_string();
        let padded = (header.len() + 3) & !3;
        let mut archive = Vec::new();
        for word in [4, padded as u32 + 8, padded as u32 + 4, header.len() as u32] {
            archive.extend(word.to_le_bytes());
        }
        archive.extend(header.as_bytes());
        archive.resize(16 + padded, 0);
        archive.extend(body);
        let path = resources.join("webview.asar");
        fs::write(&path, archive).unwrap();

        let selected = archive_for_path(&executable).unwrap();
        assert_eq!(
            selected.file_name().and_then(|name| name.to_str()),
            Some("webview.asar")
        );
        let metadata = fs::metadata(&selected).unwrap();
        let mut archive = CachedArchive {
            path: selected,
            len: metadata.len(),
            modified: metadata.modified().unwrap(),
            assets: OnceLock::new(),
        };
        let cache = archive.cache_path(directory.path()).unwrap();
        let assets = archive.load(Some(&cache)).unwrap();
        assert_eq!(assets.entry_scripts, ["123.abc.js"]);
        assert_eq!(assets.predictions, ["100.a.js", "200.b.js"]);
        assert_eq!(assets.live_targets, ["menuA"]);
        assert_eq!(read_cache(&cache).unwrap(), assets);
        fs::write(&cache, b"bad json").unwrap();
        assert_eq!(archive.load(Some(&cache)).unwrap(), assets);
        fs::remove_file(&archive.path).unwrap();
        assert_eq!(archive.load(Some(&cache)).unwrap(), assets);
        archive.modified += std::time::Duration::from_secs(1);
        assert_ne!(archive.cache_path(directory.path()).unwrap(), cache);
    }

    #[test]
    fn rejects_invalid_and_oversize_cache_entries() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("lookup.json");
        let mut assets = Assets {
            entry_scripts: vec!["123.abc.js".into()],
            live_targets: vec!["../../x".into()],
            ..Assets::default()
        };
        fs::write(&path, serde_json::to_vec(&assets).unwrap()).unwrap();
        assert!(read_cache(&path).is_none());
        assets.live_targets.clear();
        assets.menus.push("../123.abc.js".into());
        fs::write(&path, serde_json::to_vec(&assets).unwrap()).unwrap();
        assert!(read_cache(&path).is_none());
        assets.menus.clear();
        let mut content = serde_json::to_vec(&assets).unwrap();
        content.resize(MAX_CACHE as usize + 1, b' ');
        fs::write(&path, content).unwrap();
        assert!(read_cache(&path).is_none());
    }
}
