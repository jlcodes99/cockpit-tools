use rusqlite::{params, OptionalExtension};

const LEGACY_CACHE_SCHEMA_VERSION: u32 = 5;
const NO_TIMESTAMP_SENTINEL: i64 = i64::MIN;
const MAX_CACHE_ENTRY_BYTES: usize = 16 * 1024 * 1024;
const MAX_LEGACY_CACHE_BYTES: u64 = 128 * 1024 * 1024;
const CACHE_BATCH_ROWS: usize = 16;

/// Compact 14-tuple struct for `CachedTurnGroup` (serializes as a compact JSON integer array):
/// `[max_ts_ms_or_min, friendly_idx, enum_idx, resp_idx, prov_idx,
///   exact_turns, est_turns, input, output, thinking, cache_read, cache_write, est_in, est_out]`
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CompactGroupTuple(
    i64,
    u32,
    u32,
    u32,
    u32,
    usize,
    usize,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
);

/// Compact 12-tuple struct for `CachedExactTurn` (`message_id`-keyed turns for fork dedup):
/// `[ts_ms_or_min, friendly_idx, enum_idx, resp_idx, prov_idx,
///   msg_hash_hi, msg_hash_lo, input, output, thinking, cache_read, cache_write]`
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CompactExactTurnTuple(i64, u32, u32, u32, u32, u64, u64, u64, u64, u64, u64, u64);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedConvEntry {
    fp: FileFingerprint,
    src: DataSourceKind,
    steps: usize,
    cat: Option<i64>,
    #[serde(default)]
    sw: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    retry_source: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    skipped_jsonl: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sqlite_needs_transcript: Option<bool>,
    g: Vec<CompactGroupTuple>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    t: Vec<CompactExactTurnTuple>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedAnnotationEntry {
    s: u64,
    m: u64,
    t: Option<String>,
    v: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedRpcEntry {
    ms: u64,
    mm: u64,
    us: u64,
    um: u64,
    hu: bool,
    t: Option<String>,
    sc: usize,
    lm: Option<i64>,
    #[serde(default)]
    en: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedSwarmWorker {
    wid: String,
    ag: String,
    mh: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedSwarmDirEntry {
    s: u64,
    m: u64,
    cid: Option<String>,
    w: Vec<PersistedSwarmWorker>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedScanCacheFile {
    schema_version: u32,
    #[serde(default)]
    string_pool: Vec<String>,
    #[serde(default)]
    entries: HashMap<String, PersistedConvEntry>,
    #[serde(default)]
    dynamic_enum_map: HashMap<String, String>,
    #[serde(default)]
    annotations: HashMap<String, PersistedAnnotationEntry>,
    #[serde(default)]
    rpc_sessions: HashMap<String, PersistedRpcEntry>,
    #[serde(default)]
    swarm_dirs: HashMap<String, PersistedSwarmDirEntry>,
}

#[derive(Default)]
struct StringInterner {
    pool: Vec<String>,
    index: HashMap<String, u32>,
}

impl StringInterner {
    fn intern(&mut self, val: Option<&str>) -> u32 {
        let Some(s) = val.filter(|x| !x.is_empty()) else {
            return 0;
        };
        if let Some(&id) = self.index.get(s) {
            return id;
        }
        let next_id = (self.pool.len() + 1) as u32;
        self.pool.push(s.to_string());
        self.index.insert(s.to_string(), next_id);
        next_id
    }
}

#[inline]
fn pool_lookup(pool: &[String], idx: u32) -> Option<String> {
    if idx == 0 {
        None
    } else {
        pool.get((idx - 1) as usize).cloned()
    }
}

#[derive(Serialize, Deserialize)]
struct ScanCacheRow {
    strings: Vec<String>,
    entry: PersistedConvEntry,
}

fn unpack_telemetry(p_entry: PersistedConvEntry, pool: &[String]) -> CachedConversationTelemetry {
    let mut groups = Vec::with_capacity(p_entry.g.len());
    for row in p_entry.g {
        let max_ts_ms = (row.0 != NO_TIMESTAMP_SENTINEL).then_some(row.0);
        let exact = ExactTokenTotals {
            input_tokens: row.7,
            output_tokens: row.8,
            thinking_tokens: row.9,
            cache_read_tokens: row.10,
            cache_write_tokens: row.11,
            total_tokens: row
                .7
                .saturating_add(row.8)
                .saturating_add(row.9)
                .saturating_add(row.10)
                .saturating_add(row.11),
        };
        let estimated = TurnEstimatedTotals {
            input_tokens: row.12,
            output_tokens: row.13,
            total_tokens: row.12.saturating_add(row.13),
        };
        groups.push(CachedTurnGroup {
            max_ts_ms,
            model_key: RawModelKey {
                friendly_model: pool_lookup(pool, row.1),
                raw_model_enum: pool_lookup(pool, row.2),
                response_model: pool_lookup(pool, row.3),
                raw_api_provider: pool_lookup(pool, row.4),
            },
            exact_turn_count: row.5,
            estimated_turn_count: row.6,
            exact,
            estimated,
        });
    }
    let mut exact_turns = Vec::with_capacity(p_entry.t.len());
    for row in p_entry.t {
        let ts_ms = (row.0 != NO_TIMESTAMP_SENTINEL).then_some(row.0);
        exact_turns.push(CachedExactTurn {
            ts_ms,
            model_key: RawModelKey {
                friendly_model: pool_lookup(pool, row.1),
                raw_model_enum: pool_lookup(pool, row.2),
                response_model: pool_lookup(pool, row.3),
                raw_api_provider: pool_lookup(pool, row.4),
            },
            msg_hash: (row.5, row.6),
            exact: ExactTokenTotals {
                input_tokens: row.7,
                output_tokens: row.8,
                thinking_tokens: row.9,
                cache_read_tokens: row.10,
                cache_write_tokens: row.11,
                total_tokens: row
                    .7
                    .saturating_add(row.8)
                    .saturating_add(row.9)
                    .saturating_add(row.10)
                    .saturating_add(row.11),
            },
        });
    }

    CachedConversationTelemetry {
        fingerprint: p_entry.fp,
        data_source: p_entry.src,
        db_step_count: p_entry.steps,
        created_at_ms: p_entry.cat,
        is_native_swarm_worker: p_entry.sw,
        sqlite_needs_transcript: p_entry.sqlite_needs_transcript.unwrap_or(false),
        // Older caches could persist a partial fallback with the primary
        // source's fingerprint. Revisit it even when metadata is unchanged.
        retry_source: p_entry.retry_source
            // A transcript fallback or estimate always produces an unkeyed group.
            // Recheck ambiguous legacy rows once, even if the transcript is gone.
            || (p_entry.src == DataSourceKind::SqliteDb
                && p_entry.sqlite_needs_transcript.is_none()
                && !groups.is_empty())
            || (p_entry.fp.db_size > 0 && p_entry.src != DataSourceKind::SqliteDb)
            || (p_entry.fp.rpc_size > 0 && matches!(
                p_entry.src, DataSourceKind::TranscriptJsonl | DataSourceKind::SummaryOnly
            )),
        skipped_jsonl: p_entry.skipped_jsonl,
        groups,
        exact_turns,
    }
}

fn pack_telemetry(
    tel: &CachedConversationTelemetry,
    interner: &mut StringInterner,
) -> PersistedConvEntry {
    let mut g_tuples = Vec::with_capacity(tel.groups.len());
    for g in &tel.groups {
        let ts = g.max_ts_ms.unwrap_or(NO_TIMESTAMP_SENTINEL);
        let f_id = interner.intern(g.model_key.friendly_model.as_deref());
        let e_id = interner.intern(g.model_key.raw_model_enum.as_deref());
        let r_id = interner.intern(g.model_key.response_model.as_deref());
        let p_id = interner.intern(g.model_key.raw_api_provider.as_deref());
        g_tuples.push(CompactGroupTuple(
            ts,
            f_id,
            e_id,
            r_id,
            p_id,
            g.exact_turn_count,
            g.estimated_turn_count,
            g.exact.input_tokens,
            g.exact.output_tokens,
            g.exact.thinking_tokens,
            g.exact.cache_read_tokens,
            g.exact.cache_write_tokens,
            g.estimated.input_tokens,
            g.estimated.output_tokens,
        ));
    }
    let mut t_tuples = Vec::with_capacity(tel.exact_turns.len());
    for t in &tel.exact_turns {
        let ts = t.ts_ms.unwrap_or(NO_TIMESTAMP_SENTINEL);
        let f_id = interner.intern(t.model_key.friendly_model.as_deref());
        let e_id = interner.intern(t.model_key.raw_model_enum.as_deref());
        let r_id = interner.intern(t.model_key.response_model.as_deref());
        let p_id = interner.intern(t.model_key.raw_api_provider.as_deref());
        t_tuples.push(CompactExactTurnTuple(
            ts,
            f_id,
            e_id,
            r_id,
            p_id,
            t.msg_hash.0,
            t.msg_hash.1,
            t.exact.input_tokens,
            t.exact.output_tokens,
            t.exact.thinking_tokens,
            t.exact.cache_read_tokens,
            t.exact.cache_write_tokens,
        ));
    }

    PersistedConvEntry {
        fp: tel.fingerprint,
        src: tel.data_source,
        steps: tel.db_step_count,
        cat: tel.created_at_ms,
        sw: tel.is_native_swarm_worker,
        retry_source: tel.retry_source,
        skipped_jsonl: tel.skipped_jsonl,
        sqlite_needs_transcript: (tel.data_source == DataSourceKind::SqliteDb)
            .then_some(tel.sqlite_needs_transcript),
        g: g_tuples,
        t: t_tuples,
    }
}

// The parser retains usage records, never a copy of the raw conversation text.
// Bound serialized derived entries too, including pathological model identifiers.
pub(super) fn bounded_json(
    value: &impl Serialize,
    max: usize,
) -> Result<Vec<u8>, serde_json::Error> {
    struct Buffer {
        bytes: Vec<u8>,
        max: usize,
    }
    impl std::io::Write for Buffer {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if data.len() > self.max - self.bytes.len() {
                return Err(io::Error::other(
                    "usage cache entry exceeds its byte budget",
                ));
            }
            self.bytes.extend_from_slice(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut output = Buffer {
        bytes: Vec::new(),
        max,
    };
    serde_json::to_writer(&mut output, value)?;
    Ok(output.bytes)
}

pub(super) fn make_usage_cache_dir(cache: &Path, source: &Path) -> Result<(), String> {
    let source = match source.canonicalize() {
        Ok(source) => source,
        Err(error) if error.kind() == io::ErrorKind::NotFound => source.to_path_buf(),
        Err(error) => return Err(error.to_string()),
    };
    if cache
        .ancestors()
        .find_map(|path| path.canonicalize().ok())
        .is_some_and(|path| path.starts_with(&source))
    {
        return Err("usage cache resolves inside the source data directory".into());
    }
    std::fs::create_dir_all(cache).map_err(|error| error.to_string())
}

fn open_usage_cache_read(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(path, READ_ONLY_SQLITE_FLAGS)?;
    conn.busy_timeout(Duration::from_millis(100))?;
    Ok(conn)
}

fn load_jsonl_checkpoint(path: &Path, id: &str, kind: JsonlKind) -> Option<Vec<u8>> {
    let conn = open_usage_cache_read(path).ok()?;
    conn.query_row(
        "SELECT checkpoint FROM conversation WHERE id = ?1 AND checkpoint_kind = ?2
          AND length(checkpoint) <= ?3",
        params![id, jsonl_kind_value(kind), JSONL_CHECKPOINT_BYTES],
        |row| row.get(0),
    )
    .ok()
}

fn jsonl_kind_value(kind: JsonlKind) -> i64 {
    match kind {
        JsonlKind::Rpc => 1,
        JsonlKind::Transcript => 2,
    }
}

impl AntigravityScanner {
    fn data_dir_hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.data_dir.to_string_lossy().hash(&mut hasher);
        hasher.finish()
    }

    pub fn cache_file_path(&self) -> PathBuf {
        self.cache_dir.join(format!(
            "scan-cache-v6-{:016x}.sqlite",
            self.data_dir_hash()
        ))
    }

    fn legacy_cache_file_paths(&self) -> [PathBuf; 4] {
        [2, 3, 4, 5].map(|version| {
            self.cache_dir.join(format!(
                "scan-cache-v{version}-{:016x}.json",
                self.data_dir_hash()
            ))
        })
    }

    fn ensure_disk_cache_loaded(&mut self) {
        if self.cache_loaded_from_disk || !self.persist_cache {
            return;
        }
        self.cache_loaded_from_disk = true;
        match self.load_usage_cache() {
            Ok(true) => return,
            Ok(false) => {}
            Err(error) => crate::modules::logger::log_warn(&format!(
                "[Antigravity Token Usage] Could not read scan cache: {error}"
            )),
        }

        let path = self.legacy_cache_file_paths()[3].clone();
        let Ok(file) = File::open(path) else { return };
        if !file
            .metadata()
            .is_ok_and(|metadata| metadata.len() <= MAX_LEGACY_CACHE_BYTES)
        {
            return;
        }
        let reader = std::io::BufReader::new(file.take(MAX_LEGACY_CACHE_BYTES));
        let Ok(mut parsed) = serde_json::from_reader::<_, PersistedScanCacheFile>(reader) else {
            return;
        };
        if parsed.schema_version != LEGACY_CACHE_SCHEMA_VERSION {
            return;
        }
        self.telemetry_cache.extend(
            std::mem::take(&mut parsed.entries)
                .into_iter()
                .map(|(conv_id, p_entry)| {
                    (conv_id, unpack_telemetry(p_entry, &parsed.string_pool))
                }),
        );
        self.load_usage_auxiliary(parsed);
        self.cache_needs_full_write = true;
    }

    fn load_usage_cache(&mut self) -> rusqlite::Result<bool> {
        let path = self.cache_file_path();
        if !path.is_file() {
            return Ok(false);
        }
        let conn = open_usage_cache_read(&path)?;
        let Some(aux) = conn
            .query_row(
                "SELECT data FROM auxiliary WHERE id = 1 AND length(data) <= ?1",
                [MAX_CACHE_ENTRY_BYTES],
                |row| row.get::<_, Vec<u8>>(0),
            )
            .optional()?
        else {
            return Ok(false);
        };
        if let Ok(aux) = serde_json::from_slice(&aux) {
            self.load_usage_auxiliary(aux);
        }
        let mut stmt =
            conn.prepare("SELECT id, payload FROM conversation WHERE length(payload) <= ?1")?;
        let mut rows = stmt.query([MAX_CACHE_ENTRY_BYTES])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let payload: &[u8] = row.get_ref(1)?.as_blob()?;
            if let Ok(stored) = serde_json::from_slice::<ScanCacheRow>(payload) {
                self.telemetry_cache
                    .insert(id, unpack_telemetry(stored.entry, &stored.strings));
            }
        }
        Ok(true)
    }

    fn load_usage_auxiliary(&mut self, parsed: PersistedScanCacheFile) {
        for (k, v) in parsed.dynamic_enum_map {
            self.dynamic_enum_map.entry(k).or_insert(v);
        }

        for (k, a) in parsed.annotations {
            self.annotation_cache.insert(
                k,
                AnnotationCacheEntry {
                    size: a.s,
                    mtime_ms: a.m,
                    meta: AnnotationMeta {
                        title: a.t,
                        last_view_ms: a.v,
                    },
                },
            );
        }

        for (k, r) in parsed.rpc_sessions {
            self.rpc_meta_cache.insert(
                k,
                RpcMetaCacheEntry {
                    manifest_size: r.ms,
                    manifest_mtime_ms: r.mm,
                    usage_size: r.us,
                    usage_mtime_ms: r.um,
                    meta: RpcSessionMeta {
                        title: r.t,
                        step_count: r.sc,
                        last_modified_ms: r.lm,
                        has_usage: r.hu,
                        usage_size: r.us,
                        usage_mtime_ms: r.um,
                        enums: r.en,
                    },
                },
            );
        }

        for (dir_id, sd) in parsed.swarm_dirs {
            let cid_fallback = sd.cid.clone().unwrap_or_else(|| dir_id.clone());
            let workers =
                sd.w.into_iter()
                    .map(|pw| {
                        (
                            pw.wid,
                            SwarmWorkerMeta {
                                coordinator_id: cid_fallback.clone(),
                                agent_name: pw.ag,
                                model_hint: pw.mh,
                            },
                        )
                    })
                    .collect();
            self.swarm_dir_cache.insert(
                dir_id,
                SwarmDirCacheEntry {
                    size: sd.s,
                    mtime_ms: sd.m,
                    coordinator_id: sd.cid,
                    workers,
                },
            );
        }
    }

    fn write_scan_cache(
        &mut self,
        updated: HashMap<String, Option<(JsonlKind, Vec<u8>)>>,
        aux_dirty: bool,
    ) {
        if !self.persist_cache {
            return;
        }
        if let Err(error) = self.write_scan_cache_inner(updated, aux_dirty) {
            // Keep the warm snapshot available and retry the cache on the next
            // scan. The old cache is removed only after a successful commit.
            self.cache_needs_full_write = true;
            crate::modules::logger::log_warn(&format!(
                "[Antigravity Token Usage] Could not update scan cache: {error}"
            ));
        }
    }

    fn write_scan_cache_inner(
        &mut self,
        mut updated: HashMap<String, Option<(JsonlKind, Vec<u8>)>>,
        aux_dirty: bool,
    ) -> Result<(), String> {
        make_usage_cache_dir(&self.cache_dir, &self.data_dir)?;
        let error = |error: rusqlite::Error| error.to_string();
        let path = self.cache_file_path();
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err("usage cache path is a symbolic link".into());
        }
        let mut conn = Connection::open(&path).map_err(error)?;
        conn.busy_timeout(Duration::from_millis(100))
            .map_err(error)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS conversation (
                id TEXT PRIMARY KEY, payload BLOB NOT NULL,
                checkpoint_kind INTEGER, checkpoint BLOB
             );
             CREATE TABLE IF NOT EXISTS auxiliary (id INTEGER PRIMARY KEY, data BLOB NOT NULL);",
        )
        .map_err(error)?;

        if self.cache_needs_full_write {
            for id in self.telemetry_cache.keys() {
                updated.entry(id.clone()).or_insert(None);
            }
            let mut query = conn.prepare("SELECT id FROM conversation").map_err(error)?;
            let ids = query
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(error)?;
            for id in ids {
                let id = id.map_err(error)?;
                if !self.telemetry_cache.contains_key(&id) {
                    self.cache_pending_removals.insert(id);
                }
            }
        }

        let mut updated = updated.into_iter().peekable();
        let mut deleted = self.cache_pending_removals.iter().peekable();
        while updated.peek().is_some() || deleted.peek().is_some() {
            let tx = conn.transaction().map_err(error)?;
            let mut bytes = 0;
            for (id, checkpoint) in updated.by_ref().take(CACHE_BATCH_ROWS) {
                let Some(entry) = self.telemetry_cache.get(&id) else {
                    continue;
                };
                let mut interner = StringInterner::default();
                let entry = pack_telemetry(entry, &mut interner);
                let row = ScanCacheRow {
                    strings: interner.pool,
                    entry,
                };
                let Ok(payload) = bounded_json(&row, MAX_CACHE_ENTRY_BYTES) else {
                    tx.execute("DELETE FROM conversation WHERE id = ?1", [id])
                        .map_err(error)?;
                    continue;
                };
                bytes += payload.len();
                let (kind, checkpoint) = checkpoint
                    .map(|(kind, data)| (Some(jsonl_kind_value(kind)), Some(data)))
                    .unwrap_or((None, None));
                tx.execute(
                    "INSERT INTO conversation (id,payload,checkpoint_kind,checkpoint)
                     VALUES (?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload,
                       checkpoint_kind=excluded.checkpoint_kind, checkpoint=excluded.checkpoint
                     WHERE payload IS NOT excluded.payload OR checkpoint IS NOT excluded.checkpoint",
                    params![id, payload, kind, checkpoint],
                ).map_err(error)?;
                if bytes >= MAX_CACHE_ENTRY_BYTES {
                    break;
                }
            }
            for id in deleted.by_ref().take(CACHE_BATCH_ROWS) {
                if !self.telemetry_cache.contains_key(id) {
                    tx.execute("DELETE FROM conversation WHERE id = ?1", [id])
                        .map_err(error)?;
                }
            }
            tx.commit().map_err(error)?;
            if updated.peek().is_some() || deleted.peek().is_some() {
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        let has_aux = conn
            .query_row("SELECT EXISTS(SELECT 1 FROM auxiliary)", [], |r| {
                r.get::<_, bool>(0)
            })
            .map_err(error)?;
        if aux_dirty || self.cache_needs_full_write || !has_aux {
            let aux = self.prepare_usage_auxiliary();
            let data = bounded_json(&aux, MAX_CACHE_ENTRY_BYTES).map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO auxiliary (id,data) VALUES (1,?1)
                          ON CONFLICT(id) DO UPDATE SET data=excluded.data
                          WHERE data IS NOT excluded.data",
                [data],
            )
            .map_err(error)?;
        }

        self.cache_pending_removals.clear();
        self.cache_needs_full_write = false;
        for path in self.legacy_cache_file_paths() {
            let _ = std::fs::remove_file(path);
        }
        Ok(())
    }

    fn prepare_usage_auxiliary(&self) -> PersistedScanCacheFile {
        let annotations = self
            .annotation_cache
            .iter()
            .map(|(k, a)| {
                (
                    k.clone(),
                    PersistedAnnotationEntry {
                        s: a.size,
                        m: a.mtime_ms,
                        t: a.meta.title.clone(),
                        v: a.meta.last_view_ms,
                    },
                )
            })
            .collect();

        let rpc_sessions = self
            .rpc_meta_cache
            .iter()
            .map(|(k, r)| {
                (
                    k.clone(),
                    PersistedRpcEntry {
                        ms: r.manifest_size,
                        mm: r.manifest_mtime_ms,
                        us: r.usage_size,
                        um: r.usage_mtime_ms,
                        hu: r.meta.has_usage,
                        t: r.meta.title.clone(),
                        sc: r.meta.step_count,
                        lm: r.meta.last_modified_ms,
                        en: r.meta.enums.clone(),
                    },
                )
            })
            .collect();

        let swarm_dirs = self
            .swarm_dir_cache
            .iter()
            .map(|(k, sd)| {
                (
                    k.clone(),
                    PersistedSwarmDirEntry {
                        s: sd.size,
                        m: sd.mtime_ms,
                        cid: sd.coordinator_id.clone(),
                        w: sd
                            .workers
                            .iter()
                            .map(|(wid, wm)| PersistedSwarmWorker {
                                wid: wid.clone(),
                                ag: wm.agent_name.clone(),
                                mh: wm.model_hint.clone(),
                            })
                            .collect(),
                    },
                )
            })
            .collect();

        PersistedScanCacheFile {
            schema_version: LEGACY_CACHE_SCHEMA_VERSION,
            dynamic_enum_map: self.dynamic_enum_map.clone(),
            annotations,
            rpc_sessions,
            swarm_dirs,
            ..Default::default()
        }
    }

    #[cfg(test)]
    fn write_legacy_cache_fixture(&self, schema_version: u32, index: usize) {
        let mut legacy = self.prepare_usage_auxiliary();
        legacy.schema_version = schema_version;
        let mut interner = StringInterner::default();
        legacy.entries = self
            .telemetry_cache
            .iter()
            .map(|(id, entry)| (id.clone(), pack_telemetry(entry, &mut interner)))
            .collect();
        legacy.string_pool = interner.pool;
        std::fs::create_dir_all(&self.cache_dir).unwrap();
        let file = File::create(&self.legacy_cache_file_paths()[index]).unwrap();
        serde_json::to_writer(file, &legacy).unwrap();
    }
}
