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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::process::Command;
    use std::time::UNIX_EPOCH;

    #[test]
    fn cold_paths_use_persisted_checkpoints_and_backfill_memory() {
        // Set profile and storage paths on the child test process only.
        const FIXTURE_ROOT: &str = "COCKPIT_TOKEN_STATS_TEST_ROOT";
        let Some(root) = std::env::var_os(FIXTURE_ROOT).map(PathBuf::from) else {
            let root = tempfile::tempdir().unwrap();
            let name = format!(
                "{}::cold_paths_use_persisted_checkpoints_and_backfill_memory",
                module_path!().split_once("::").unwrap().1
            );
            let mut command = Command::new(std::env::current_exe().unwrap());
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x08000000);
            }
            let output = command
                .args(["--exact", &name, "--nocapture"])
                .env(FIXTURE_ROOT, root.path())
                .env("CODEX_HOME", root.path().join("profile"))
                .env("COCKPIT_TOOLS_TEST_DATA_DIR", root.path().join("app-data"))
                .env_remove("CHATGPT_PLAN_TEST_SERVER")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed"),
                "{stdout}\n{}",
                String::from_utf8_lossy(&output.stderr),
            );
            return;
        };

        let profile = root.join("profile");
        let app_data = root.join("app-data");
        fs::create_dir_all(profile.join("sessions")).unwrap();
        fs::create_dir_all(&app_data).unwrap();
        let state_db = profile.join("state_5.sqlite");
        let state = create_threads_table(&state_db);
        let usage_db = app_data.join("codex_session_usage.sqlite");
        let usage = Connection::open(&usage_db).unwrap();
        usage
            .execute_batch(
                "CREATE TABLE session_log_sync(file_path TEXT PRIMARY KEY, last_modified INTEGER, last_size INTEGER);
                 CREATE TABLE session_parser_checkpoints(file_path TEXT PRIMARY KEY, state TEXT);",
            )
            .unwrap();

        let fixtures = [
            ("compressed", true, (12, 4, 17)),
            ("plain", false, (25, 8, 33)),
        ];
        for (id, compressed, totals) in fixtures {
            let relative = PathBuf::from(format!("sessions/rollout-{id}.jsonl"));
            let plain = profile.join(&relative);
            let path = if compressed {
                plain.with_extension("jsonl.zst")
            } else {
                plain.clone()
            };
            // No token event on disk. Only a hit on the checkpoint can return totals.
            write_rollout(&path, id, None);
            let state_path = if compressed { relative } else { plain.clone() };
            insert_thread(&state, id, &state_path);
            let metadata = fs::metadata(&path).unwrap();
            let modified = metadata
                .modified()
                .unwrap()
                .duration_since(UNIX_EPOCH)
                .unwrap();
            let key = plain.to_str().unwrap();
            usage
                .execute(
                    "INSERT INTO session_log_sync VALUES (?1, ?2, ?3)",
                    rusqlite::params![key, modified.as_nanos() as i64, metadata.len() as i64],
                )
                .unwrap();
            usage
                .execute(
                    "INSERT INTO session_parser_checkpoints VALUES (?1, ?2)",
                    rusqlite::params![
                        key,
                        json!({
                            "complete": true,
                            "compressed": compressed,
                            "latest_token_totals": totals
                        })
                        .to_string()
                    ],
                )
                .unwrap();
        }
        // This file would fail an instance-wide snapshot scan.
        fs::write(
            profile.join("sessions/rollout-unrelated.jsonl.zst"),
            b"invalid frame",
        )
        .unwrap();
        drop(state);
        drop(usage);
        SESSION_ROLLOUT_PATH_CACHE.lock().unwrap().clear();
        TOKEN_STATS_CACHE.lock().unwrap().clear();

        let read = || {
            get_session_token_stats_across_instances(vec!["plain".into(), "compressed".into()])
                .unwrap()
                .into_iter()
                .map(|row| {
                    (
                        row.session_id,
                        (row.input_tokens, row.output_tokens, row.total_tokens),
                    )
                })
                .collect::<Vec<_>>()
        };
        let expected = fixtures.map(|(id, _, totals)| (id.to_owned(), totals));
        assert_eq!(read(), expected);
        for (id, compressed, totals) in fixtures {
            let suffix = if compressed { ".jsonl.zst" } else { ".jsonl" };
            let path = profile.join(format!("sessions/rollout-{id}{suffix}"));
            assert_eq!(
                SESSION_ROLLOUT_PATH_CACHE
                    .lock()
                    .unwrap()
                    .get(id)
                    .map(|entry| &entry.path),
                Some(&path)
            );
            assert_eq!(
                read_cached_token_stats_from_memory(&path, &fs::metadata(&path).unwrap()),
                Some(Some(totals)),
            );
        }
        fs::remove_file(state_db).unwrap();
        fs::remove_file(usage_db).unwrap();
        assert_eq!(read(), expected);
        verify_snapshot_fallback_order(&root);
    }

    fn verify_snapshot_fallback_order(root: &Path) {
        let id = "token-stats-duplicate";
        let primary = root.join("first");
        let secondary = root.join("second");
        let first = primary.join("sessions/rollout-first.jsonl");
        let second = primary.join("sessions/rollout-second.jsonl");
        let third = secondary.join("sessions/rollout-third.jsonl");
        write_rollout(&first, id, None);
        write_rollout(&second, id, None);
        write_rollout(&third, id, Some((30, 3, 33)));
        // Verify degradation on both absent databases and incompatible schemas.
        Connection::open(primary.join("state_5.sqlite"))
            .unwrap()
            .execute_batch("CREATE TABLE threads(id TEXT PRIMARY KEY)")
            .unwrap();
        let lookup = || {
            let mut lookup = TokenStatsLookup {
                pending: HashSet::from([id.to_owned()]),
                ..Default::default()
            };
            lookup
                .search_instances(
                    [("first", &primary), ("second", &secondary)]
                        .map(|(id, path)| CodexSyncInstance {
                            id: id.into(),
                            name: id.into(),
                            data_dir: path.clone(),
                            last_pid: None,
                        })
                        .into(),
                )
                .unwrap();
            assert_eq!(lookup.stats.len(), 1);
            lookup.stats[0].input_tokens
        };
        assert_eq!(lookup(), 30);
        assert!(!SESSION_ROLLOUT_PATH_CACHE.lock().unwrap().contains_key(id));
        write_rollout(&second, id, Some((20, 2, 22)));
        assert_eq!(lookup(), 20);
        write_rollout(&first, id, Some((10, 1, 11)));
        assert_eq!(lookup(), 10);
        assert_eq!(
            SESSION_ROLLOUT_PATH_CACHE
                .lock()
                .unwrap()
                .remove(id)
                .map(|entry| entry.path),
            Some(first)
        );
    }

    fn create_threads_table(db: &Path) -> Connection {
        let conn = Connection::open(db).unwrap();
        conn.execute_batch("CREATE TABLE threads(id TEXT PRIMARY KEY, rollout_path TEXT)")
            .unwrap();
        conn
    }

    fn insert_thread(conn: &Connection, id: &str, path: &Path) {
        conn.execute(
            "INSERT INTO threads VALUES (?1, ?2)",
            rusqlite::params![id, path.to_str().unwrap()],
        )
        .unwrap();
    }

    fn write_rollout(path: &Path, id: &str, totals: Option<TokenTotals>) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let meta = json!({"type": "session_meta", "payload": {"id": id, "cwd": "/tmp/project"}});
        let mut text = format!("{meta}\n");
        if let Some((input, output, total)) = totals {
            let event = json!({
                "type": "event_msg",
                "payload": {
                    "type": "token_count",
                    "info": {"total_token_usage": {
                        "input_tokens": input, "output_tokens": output, "total_tokens": total
                    }}
                },
            });
            text.push_str(&format!("{event}\n"));
        }
        let bytes = if rollout_reader::is_compressed(path) {
            zstd::stream::encode_all(text.as_bytes(), 0).unwrap()
        } else {
            text.into_bytes()
        };
        fs::write(path, bytes).unwrap();
    }
}
