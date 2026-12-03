use super::{
    collect_instances, load_thread_snapshots, normalize_session_id_list,
    read_token_stats_from_rollout, rollout_reader, CachedRolloutPath, CodexSessionTokenStats,
    CodexSyncInstance, TokenStatsCacheEntry, SESSION_DIRS, SESSION_ROLLOUT_PATH_CACHE,
    TOKEN_STATS_CACHE,
};
use crate::modules::codex_session_usage;
use rusqlite::{params_from_iter, Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

type TokenTotals = (u64, u64, u64);

pub(super) fn read_cached_token_stats_from_memory(
    path: &Path,
    metadata: &Metadata,
) -> Option<Option<TokenTotals>> {
    let cache = TOKEN_STATS_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.get(path).and_then(|entry| {
        (entry.file_len == metadata.len() && entry.modified_at == metadata.modified().ok())
            .then_some(entry.stats)
    })
}

pub(super) fn store_token_stats_in_memory(
    path: &Path,
    metadata: &Metadata,
    stats: Option<TokenTotals>,
) {
    TOKEN_STATS_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(
            path.to_path_buf(),
            TokenStatsCacheEntry {
                file_len: metadata.len(),
                modified_at: metadata.modified().ok(),
                stats,
            },
        );
}

pub fn get_session_token_stats_across_instances(
    session_ids: Vec<String>,
) -> Result<Vec<CodexSessionTokenStats>, String> {
    let pending = normalize_session_id_list(session_ids);
    if pending.is_empty() {
        return Ok(Vec::new());
    }

    let cached_paths: Vec<_> = SESSION_ROLLOUT_PATH_CACHE
        .lock()
        .map(|cache| {
            pending
                .iter()
                .filter_map(|id| cache.get(id).map(|path| (id.clone(), path.clone())))
                .collect()
        })
        .unwrap_or_default();
    let mut lookup = TokenStatsLookup {
        pending,
        ..Default::default()
    };
    let mut listed_paths = Vec::new();
    let cached_candidates = cached_paths
        .into_iter()
        .map(|(id, entry)| {
            if entry.unique_in_listing {
                listed_paths.push((id.clone(), entry.path.clone()));
            }
            (id, entry.path)
        })
        .collect();
    lookup.resolve(cached_candidates, false);
    // A path known to be unique only needs rediscovery if it disappeared.
    for (id, path) in listed_paths {
        if lookup.pending.contains(&id) && path.is_file() {
            lookup.pending.remove(&id);
        }
    }
    if !lookup.pending.is_empty() {
        lookup.search_instances(collect_instances()?)?;
    }
    lookup
        .stats
        .sort_by(|left, right| left.session_id.cmp(&right.session_id));
    Ok(lookup.stats)
}

#[derive(Default)]
struct TokenStatsLookup {
    pending: HashSet<String>,
    stats: Vec<CodexSessionTokenStats>,
    seen_without_stats: HashSet<String>,
}

impl TokenStatsLookup {
    fn search_instances(&mut self, instances: Vec<CodexSyncInstance>) -> Result<(), String> {
        for instance in instances {
            self.resolve(lookup_thread_paths(&instance.data_dir, &self.pending), true);
            if self.pending.is_empty() {
                break;
            }

            let candidates = load_thread_snapshots(&instance)?
                .into_iter()
                .filter(|snapshot| self.pending.contains(&snapshot.id))
                .map(|snapshot| (snapshot.id, snapshot.rollout_path))
                .collect();
            self.resolve(candidates, true);
            if self.pending.is_empty() {
                break;
            }
        }
        Ok(())
    }

    fn resolve(&mut self, candidates: Vec<(String, PathBuf)>, discovered: bool) {
        let paths = candidates
            .iter()
            .map(|(_, path)| path)
            .collect::<HashSet<_>>();
        let totals = load_token_stats(paths);
        let mut cache_entries = Vec::new();
        for (id, path) in candidates {
            if !self.pending.contains(&id) {
                continue;
            }
            let Some(&(input_tokens, output_tokens, total_tokens)) = totals.get(path.as_path())
            else {
                if discovered {
                    self.seen_without_stats.insert(id);
                }
                continue;
            };
            self.pending.remove(&id);
            // Leave fallback selections uncached so an earlier copy can acquire tokens later.
            if discovered && !self.seen_without_stats.contains(&id) {
                cache_entries.push((
                    id.clone(),
                    CachedRolloutPath {
                        path,
                        unique_in_listing: false,
                    },
                ));
            }
            self.stats.push(CodexSessionTokenStats {
                session_id: id,
                input_tokens,
                output_tokens,
                total_tokens,
            });
        }
        if !cache_entries.is_empty() {
            if let Ok(mut cache) = SESSION_ROLLOUT_PATH_CACHE.lock() {
                cache.extend(cache_entries);
            }
        }
    }
}

fn lookup_thread_paths(root: &Path, pending: &HashSet<String>) -> Vec<(String, PathBuf)> {
    let Some(database) = [
        root.join("state_5.sqlite"),
        root.join("sqlite/state_5.sqlite"),
    ]
    .into_iter()
    .find(|path| path.is_file()) else {
        return Vec::new();
    };
    let Ok(conn) = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return Vec::new();
    };
    let _ = conn.busy_timeout(Duration::from_millis(50));
    let ids = pending.iter().collect::<Vec<_>>();
    let rollout_roots = SESSION_DIRS
        .iter()
        .filter_map(|dir| root.join(dir).canonicalize().ok())
        .collect::<Vec<_>>();
    let mut paths = Vec::new();
    for batch in ids.chunks(500) {
        let placeholders = vec!["?"; batch.len()].join(",");
        let Ok(mut statement) = conn.prepare(&format!(
            "SELECT id, rollout_path FROM threads WHERE id IN ({placeholders}) AND rollout_path IS NOT NULL"
        )) else {
            break;
        };
        let Ok(rows) = statement.query_map(params_from_iter(batch.iter().copied()), |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }) else {
            continue;
        };
        for (id, path) in rows.flatten() {
            if let Some(path) = resolve_existing_rollout_path(&root.join(path), &rollout_roots) {
                paths.push((id, path));
            }
        }
    }
    paths
}

fn resolve_existing_rollout_path(path: &Path, rollout_roots: &[PathBuf]) -> Option<PathBuf> {
    let plain = if rollout_reader::is_compressed(path) {
        path.with_extension("")
    } else {
        path.to_path_buf()
    };
    if plain
        .extension()
        .is_none_or(|extension| extension != "jsonl")
    {
        return None;
    }
    [plain.clone(), plain.with_extension("jsonl.zst")]
        .into_iter()
        .find(|candidate| {
            candidate.is_file()
                && candidate.canonicalize().is_ok_and(|resolved| {
                    rollout_roots.iter().any(|root| resolved.starts_with(root))
                })
        })
}

fn load_token_stats(paths: HashSet<&PathBuf>) -> HashMap<PathBuf, TokenTotals> {
    let mut stats = HashMap::new();
    let mut checkpoint_candidates = HashMap::new();
    for path in paths {
        let Ok(metadata) = fs::metadata(path) else {
            continue;
        };
        match read_cached_token_stats_from_memory(path, &metadata) {
            Some(Some(totals)) => {
                stats.insert(path.clone(), totals);
            }
            Some(None) => {}
            None => {
                checkpoint_candidates.insert(path.clone(), metadata);
            }
        }
    }

    let paths = checkpoint_candidates.keys().cloned().collect::<Vec<_>>();
    let persisted = codex_session_usage::lookup_cached_rollout_token_stats(&paths);
    let mut need_rollout_read = Vec::new();
    for (path, metadata) in checkpoint_candidates {
        // Recheck the identity after SQLite's validation before backfilling memory.
        // The stored metadata predates the query, so later edits invalidate the entry.
        if let Some(&totals) = persisted.get(&path).filter(|_| {
            fs::metadata(&path).is_ok_and(|current| {
                current.len() == metadata.len()
                    && current.modified().ok() == metadata.modified().ok()
            })
        }) {
            store_token_stats_in_memory(&path, &metadata, Some(totals));
            stats.insert(path, totals);
        } else {
            need_rollout_read.push(path);
        }
    }

    stats.extend(read_rollout_stats(need_rollout_read));
    stats
}

fn read_rollout_stats(paths: Vec<PathBuf>) -> Vec<(PathBuf, TokenTotals)> {
    let worker_count = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(2)
        .min(4)
        .min(paths.len());
    if worker_count <= 1 {
        return paths
            .into_iter()
            .filter_map(|path| read_token_stats_from_rollout(&path).map(|stats| (path, stats)))
            .collect();
    }

    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let workers = (0..worker_count)
            .map(|_| {
                scope.spawn(|| {
                    let mut stats = Vec::new();
                    while let Some(path) = paths.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if let Some(totals) = read_token_stats_from_rollout(path) {
                            stats.push((path.clone(), totals));
                        }
                    }
                    stats
                })
            })
            .collect::<Vec<_>>();
        workers
            .into_iter()
            .filter_map(|worker| worker.join().ok())
            .flatten()
            .collect()
    })
}
