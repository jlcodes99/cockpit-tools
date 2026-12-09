//! Local multi-provider token and reference-cost usage scanner for Orca ADE.
//!
//! Strictly read-only against Orca's files: scans isolated Cockpit-bound agent homes
//! (`<userData>/cockpit-providers/*`) and Orca's native managed homes (`codex-accounts/*`,
//! `claude-profiles/*`, `codex-runtime-home/*`), plus read-only fallback snapshots
//! (`orca-codex-usage.json`, `orca-claude-usage.json`, `orca-opencode-usage.json`,
//! `orca-muse-usage.json`), producing the shared `T3CodeUsageResponse` contract.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use chrono::{DateTime, Duration as ChronoDuration, Local, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::modules::antigravity_token_usage::pricing::resolve_model_pricing_at;
use crate::modules::codex_local_access::estimate_known_model_token_cost_usd;
use crate::modules::t3code_usage::{T3CodeUsageQuery, T3CodeUsageResponse};
use crate::modules::{atomic_write, config};

use super::paths_and_process::{default_user_data_dir, resolve_running_state};

const ORCA_USAGE_CACHE_FILE: &str = "orca_usage_cache.json";
const MAX_CACHED_ENTRIES: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CachedUsageEntry {
    state_dir: String,
    fetched_at: i64,
    summary: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedUsageCache {
    #[serde(default)]
    entries: HashMap<String, CachedUsageEntry>,
}

fn cache_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn normalize_range_days(days: u32) -> u32 {
    match days {
        0..=1 => 1,
        2..=7 => 7,
        8..=30 => 30,
        _ => 90,
    }
}

fn cache_key(days: u32) -> String {
    format!("__default__:{}", normalize_range_days(days))
}

fn cache_path() -> Result<PathBuf, String> {
    Ok(config::get_data_dir()?.join(ORCA_USAGE_CACHE_FILE))
}

fn read_cached_entry(days: u32) -> Option<CachedUsageEntry> {
    let path = cache_path().ok()?;
    let _guard = cache_lock().lock().unwrap_or_else(|e| e.into_inner());
    let raw = fs::read_to_string(&path).ok()?;
    let parsed: PersistedUsageCache = atomic_write::parse_json_with_auto_restore(&path, &raw).ok()?;
    parsed.entries.get(&cache_key(days)).cloned()
}

fn save_cached_entry(days: u32, entry: CachedUsageEntry) {
    let Ok(path) = cache_path() else {
        return;
    };
    let _guard = cache_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut cache: PersistedUsageCache = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| atomic_write::parse_json_with_auto_restore(&path, &raw).ok())
        .unwrap_or_default();
    cache.entries.insert(cache_key(days), entry);
    if cache.entries.len() > MAX_CACHED_ENTRIES {
        let mut keys: Vec<(String, i64)> = cache
            .entries
            .iter()
            .map(|(k, v)| (k.clone(), v.fetched_at))
            .collect();
        keys.sort_by_key(|(_, ts)| *ts);
        let drop_n = cache.entries.len().saturating_sub(MAX_CACHED_ENTRIES);
        for (old_k, _) in keys.into_iter().take(drop_n) {
            cache.entries.remove(&old_k);
        }
    }
    if let Ok(serialized) = serde_json::to_string(&cache) {
        let _ = atomic_write::write_string_atomic(&path, &serialized);
    }
}

#[derive(Debug, Clone, Default)]
struct BucketAccum {
    day: String,
    hour_start: Option<String>,
    provider: String,
    model: String,
    source_path: String,
    uncached_input: u64,
    cached_input: u64,
    cache_creation: u64,
    output: u64,
    reasoning: u64,
    cost_usd: f64,
    cache_savings_usd: f64,
    cat_input_usd: f64,
    cat_cache_read_usd: f64,
    cat_cache_write_usd: f64,
    cat_output_usd: f64,
    records: u64,
    unpriced_records: u64,
    session_ids: HashSet<String>,
}

#[derive(Debug, Clone, Default)]
struct SourceAccum {
    provider: String,
    home_path: String,
    scanned_files: u64,
    malformed_records: u64,
    sessions: HashSet<String>,
}

struct UsageEventRecord<'a> {
    ts_ms: i64,
    provider: &'a str,
    model: &'a str,
    source_path: &'a str,
    session_id: &'a str,
    uncached_input: u64,
    cached_input: u64,
    cache_creation: u64,
    output: u64,
    reasoning: u64,
}

fn price_event(
    provider: &str,
    model: &str,
    ts_ms: i64,
    uncached_input: u64,
    cached_input: u64,
    cache_creation: u64,
    output: u64,
) -> (f64, f64, f64, f64, f64, f64, bool) {
    let clean_model = model.trim();
    if clean_model.is_empty() || clean_model == "unknown" {
        return (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
    }

    if provider == "codex" {
        let total_in = uncached_input.saturating_add(cached_input);
        if let Some(total_cost) =
            estimate_known_model_token_cost_usd(clean_model, total_in, cached_input, output)
        {
            let full_uncached_cost =
                estimate_known_model_token_cost_usd(clean_model, total_in, 0, output)
                    .unwrap_or(total_cost);
            let savings = (full_uncached_cost - total_cost).max(0.0);
            let out_only =
                estimate_known_model_token_cost_usd(clean_model, 0, 0, output).unwrap_or(0.0);
            let in_only =
                estimate_known_model_token_cost_usd(clean_model, uncached_input, 0, 0)
                    .unwrap_or(0.0);
            let cache_read_only = (total_cost - out_only - in_only).max(0.0);
            return (
                total_cost,
                savings,
                in_only,
                cache_read_only,
                0.0,
                out_only,
                true,
            );
        }
    }

    let lower = clean_model.to_ascii_lowercase();
    let known_family = lower.contains("claude")
        || lower.contains("gemini")
        || lower.contains("argon")
        || lower.contains("carbon")
        || lower.contains("neon")
        || lower.contains("hydrogen")
        || lower.contains("orchestrator")
        || lower.starts_with("gpt-")
        || lower.starts_with("o1")
        || lower.starts_with("o3")
        || lower.starts_with("o4");
    if !known_family {
        return (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
    }

    let rate = resolve_model_pricing_at(clean_model, Some(ts_ms));
    let in_usd = (uncached_input as f64) * rate.input_usd_per_million / 1_000_000.0;
    let cr_usd = (cached_input as f64) * rate.cache_read_usd_per_million / 1_000_000.0;
    let cw_usd = (cache_creation as f64) * rate.cache_write_usd_per_million / 1_000_000.0;
    let out_usd = (output as f64) * rate.output_usd_per_million / 1_000_000.0;
    let total = in_usd + cr_usd + cw_usd + out_usd;
    let full_if_no_cache =
        (cached_input as f64) * (rate.input_usd_per_million - rate.cache_read_usd_per_million).max(0.0)
            / 1_000_000.0;
    (total, full_if_no_cache, in_usd, cr_usd, cw_usd, out_usd, true)
}

fn parse_timestamp_ms(val: Option<&Value>, fallback_ms: i64) -> i64 {
    let Some(v) = val else {
        return fallback_ms;
    };
    if let Some(n) = v.as_i64() {
        return if n > 10_000_000_000 { n } else { n * 1000 };
    }
    if let Some(f) = v.as_f64() {
        let n = f as i64;
        return if n > 10_000_000_000 { n } else { n * 1000 };
    }
    if let Some(s) = v.as_str() {
        if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
            return dt.timestamp_millis();
        }
        if let Ok(n) = s.parse::<i64>() {
            return if n > 10_000_000_000 { n } else { n * 1000 };
        }
    }
    fallback_ms
}

fn format_day_and_hour(ts_ms: i64, hourly: bool) -> (String, Option<String>) {
    let utc_dt = Utc
        .timestamp_millis_opt(ts_ms)
        .single()
        .unwrap_or_else(Utc::now);
    let local_dt = utc_dt.with_timezone(&Local);
    let day = local_dt.format("%Y-%m-%d").to_string();
    let hour_start = if hourly {
        let floored = utc_dt
            .with_minute(0)
            .and_then(|d| d.with_second(0))
            .and_then(|d| d.with_nanosecond(0))
            .unwrap_or(utc_dt);
        Some(floored.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
    } else {
        None
    };
    (day, hour_start)
}

fn record_event(
    buckets: &mut HashMap<String, BucketAccum>,
    hourly: bool,
    since_ms: i64,
    until_ms: i64,
    since_day: &str,
    until_day: &str,
    ev: UsageEventRecord<'_>,
) {
    if hourly {
        if ev.ts_ms < since_ms || ev.ts_ms > until_ms {
            return;
        }
    }
    let (day, hour_start) = format_day_and_hour(ev.ts_ms, hourly);
    if !hourly && (day.as_str() < since_day || day.as_str() > until_day) {
        return;
    }

    let total_toks = ev
        .uncached_input
        .saturating_add(ev.cached_input)
        .saturating_add(ev.cache_creation)
        .saturating_add(ev.output);
    if total_toks == 0 {
        return;
    }

    let model_norm = if ev.model.trim().is_empty() {
        "unknown"
    } else {
        ev.model.trim()
    };
    let period_key = hour_start.as_deref().unwrap_or(day.as_str());
    let key = format!(
        "{}|{}|{}|{}",
        period_key, ev.provider, model_norm, ev.source_path
    );
    let (cost, savings, cat_in, cat_cr, cat_cw, cat_out, priced) = price_event(
        ev.provider,
        model_norm,
        ev.ts_ms,
        ev.uncached_input,
        ev.cached_input,
        ev.cache_creation,
        ev.output,
    );

    let entry = buckets.entry(key).or_insert_with(|| BucketAccum {
        day: day.clone(),
        hour_start: hour_start.clone(),
        provider: ev.provider.to_string(),
        model: model_norm.to_string(),
        source_path: ev.source_path.to_string(),
        ..Default::default()
    });
    entry.uncached_input = entry.uncached_input.saturating_add(ev.uncached_input);
    entry.cached_input = entry.cached_input.saturating_add(ev.cached_input);
    entry.cache_creation = entry.cache_creation.saturating_add(ev.cache_creation);
    entry.output = entry.output.saturating_add(ev.output);
    entry.reasoning = entry.reasoning.saturating_add(ev.reasoning);
    entry.cost_usd += cost;
    entry.cache_savings_usd += savings;
    entry.cat_input_usd += cat_in;
    entry.cat_cache_read_usd += cat_cr;
    entry.cat_cache_write_usd += cat_cw;
    entry.cat_output_usd += cat_out;
    entry.records += 1;
    if !priced {
        entry.unpriced_records += 1;
    }
    if !ev.session_id.is_empty() {
        entry.session_ids.insert(ev.session_id.to_string());
    }
}

fn collect_jsonl_files(root: &Path, out: &mut Vec<PathBuf>, max_depth: usize) {
    if max_depth == 0 || !root.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_jsonl_files(&path, out, max_depth - 1);
        } else if path.extension().is_some_and(|e| e == "jsonl") {
            out.push(path);
        }
    }
}

fn file_mtime_ms(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or_else(|| Utc::now().timestamp_millis())
}

fn scan_codex_home(
    home_dir: &Path,
    hourly: bool,
    since_ms: i64,
    until_ms: i64,
    since_day: &str,
    until_day: &str,
    cutoff_mtime_ms: i64,
    seen_files: &mut HashSet<PathBuf>,
    buckets: &mut HashMap<String, BucketAccum>,
) -> SourceAccum {
    let sessions_dir = home_dir.join("sessions");
    let home_str = home_dir.to_string_lossy().into_owned();
    let mut source = SourceAccum {
        provider: "codex".to_string(),
        home_path: home_str.clone(),
        ..Default::default()
    };
    if !sessions_dir.is_dir() {
        return source;
    }
    let mut files = Vec::new();
    collect_jsonl_files(&sessions_dir, &mut files, 6);
    for file_path in files {
        let canon = fs::canonicalize(&file_path).unwrap_or_else(|_| file_path.clone());
        if !seen_files.insert(canon) {
            continue;
        }
        let mtime = file_mtime_ms(&file_path);
        if mtime < cutoff_mtime_ms {
            continue;
        }
        let Ok(file) = fs::File::open(&file_path) else {
            continue;
        };
        source.scanned_files += 1;
        let session_id = file_path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| file_path.to_string_lossy().into_owned());
        let mut current_model = "gpt-5-codex".to_string();
        let mut prev_totals: Option<(u64, u64, u64, u64)> = None;
        let mut had_tokens = false;

        let reader = BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(doc) = serde_json::from_str::<Value>(trimmed) else {
                source.malformed_records += 1;
                continue;
            };
            let msg_type = doc.get("type").and_then(Value::as_str).unwrap_or("");
            if msg_type == "turn_context" {
                if let Some(m) = doc
                    .get("payload")
                    .and_then(|p| p.get("model"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    current_model = m.to_string();
                }
                continue;
            }
            if msg_type == "session_meta" {
                if let Some(m) = doc
                    .get("payload")
                    .and_then(|p| p.get("model"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    current_model = m.to_string();
                }
                continue;
            }
            if msg_type != "event_msg" {
                continue;
            }
            let Some(payload) = doc.get("payload") else {
                continue;
            };
            if payload.get("type").and_then(Value::as_str) != Some("token_count") {
                continue;
            }
            let Some(info) = payload.get("info") else {
                continue;
            };
            let ts_ms = parse_timestamp_ms(doc.get("timestamp"), mtime);

            let delta = if let Some(tot) = info.get("total_token_usage").and_then(Value::as_object)
            {
                let in_t = tot.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
                let cached_t = tot
                    .get("cached_input_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    .min(in_t);
                let out_t = tot
                    .get("output_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let reas_t = tot
                    .get("reasoning_output_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    .min(out_t);
                let next = (in_t, cached_t, out_t, reas_t);
                if let Some(prev) = prev_totals {
                    if next == prev {
                        continue;
                    }
                    prev_totals = Some(next);
                    if in_t >= prev.0 && out_t >= prev.2 {
                        let d_in = in_t - prev.0;
                        let d_cached = cached_t.saturating_sub(prev.1).min(d_in);
                        let d_out = out_t - prev.2;
                        let d_reas = reas_t.saturating_sub(prev.3).min(d_out);
                        (d_in.saturating_sub(d_cached), d_cached, d_out, d_reas)
                    } else {
                        (in_t.saturating_sub(cached_t), cached_t, out_t, reas_t)
                    }
                } else {
                    prev_totals = Some(next);
                    if let Some(last) = info.get("last_token_usage").and_then(Value::as_object) {
                        let l_in = last.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
                        let l_ca = last
                            .get("cached_input_tokens")
                            .and_then(Value::as_u64)
                            .unwrap_or(0)
                            .min(l_in);
                        let l_out = last
                            .get("output_tokens")
                            .and_then(Value::as_u64)
                            .unwrap_or(0);
                        let l_re = last
                            .get("reasoning_output_tokens")
                            .and_then(Value::as_u64)
                            .unwrap_or(0)
                            .min(l_out);
                        (l_in.saturating_sub(l_ca), l_ca, l_out, l_re)
                    } else {
                        (in_t.saturating_sub(cached_t), cached_t, out_t, reas_t)
                    }
                }
            } else if let Some(last) = info.get("last_token_usage").and_then(Value::as_object) {
                let l_in = last.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
                let l_ca = last
                    .get("cached_input_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    .min(l_in);
                let l_out = last
                    .get("output_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let l_re = last
                    .get("reasoning_output_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    .min(l_out);
                (l_in.saturating_sub(l_ca), l_ca, l_out, l_re)
            } else {
                continue;
            };

            had_tokens = true;
            record_event(
                buckets,
                hourly,
                since_ms,
                until_ms,
                since_day,
                until_day,
                UsageEventRecord {
                    ts_ms,
                    provider: "codex",
                    model: &current_model,
                    source_path: &home_str,
                    session_id: &session_id,
                    uncached_input: delta.0,
                    cached_input: delta.1,
                    cache_creation: 0,
                    output: delta.2,
                    reasoning: delta.3,
                },
            );
        }
        if had_tokens {
            source.sessions.insert(session_id);
        }
    }
    source
}

#[derive(Clone)]
struct ClaudeMessageUsage {
    ts_ms: i64,
    model: String,
    uncached_input: u64,
    cache_read: u64,
    cache_write: u64,
    output: u64,
}

fn scan_claude_home(
    home_dir: &Path,
    hourly: bool,
    since_ms: i64,
    until_ms: i64,
    since_day: &str,
    until_day: &str,
    cutoff_mtime_ms: i64,
    seen_files: &mut HashSet<PathBuf>,
    buckets: &mut HashMap<String, BucketAccum>,
) -> SourceAccum {
    let home_str = home_dir.to_string_lossy().into_owned();
    let mut source = SourceAccum {
        provider: "claude".to_string(),
        home_path: home_str.clone(),
        ..Default::default()
    };
    let mut files = Vec::new();
    for sub in ["projects", "transcripts"] {
        let dir = home_dir.join(sub);
        if dir.is_dir() {
            collect_jsonl_files(&dir, &mut files, 5);
        }
    }
    for file_path in files {
        let canon = fs::canonicalize(&file_path).unwrap_or_else(|_| file_path.clone());
        if !seen_files.insert(canon) {
            continue;
        }
        let mtime = file_mtime_ms(&file_path);
        if mtime < cutoff_mtime_ms {
            continue;
        }
        let Ok(file) = fs::File::open(&file_path) else {
            continue;
        };
        source.scanned_files += 1;
        let session_id = file_path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| file_path.to_string_lossy().into_owned());

        let mut per_msg: HashMap<String, ClaudeMessageUsage> = HashMap::new();
        let mut anon_idx = 0usize;
        let reader = BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(doc) = serde_json::from_str::<Value>(trimmed) else {
                source.malformed_records += 1;
                continue;
            };
            let Some(message) = doc.get("message").or_else(|| {
                (doc.get("usage").is_some() && doc.get("model").is_some()).then_some(&doc)
            }) else {
                continue;
            };
            let Some(usage) = message.get("usage").and_then(Value::as_object) else {
                continue;
            };
            let uncached_input = usage
                .get("input_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let cache_read = usage
                .get("cache_read_input_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let cache_write = usage
                .get("cache_creation_input_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let output = usage
                .get("output_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if uncached_input + cache_read + cache_write + output == 0 {
                continue;
            }

            let model = message
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or("claude-sonnet-4-5")
                .to_string();
            let ts_ms = parse_timestamp_ms(
                doc.get("timestamp").or_else(|| message.get("timestamp")),
                mtime,
            );
            let msg_key = message
                .get("id")
                .or_else(|| doc.get("requestId"))
                .or_else(|| doc.get("uuid"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    anon_idx += 1;
                    format!("anon-{anon_idx}")
                });

            let entry = per_msg.entry(msg_key).or_insert(ClaudeMessageUsage {
                ts_ms,
                model: model.clone(),
                uncached_input,
                cache_read,
                cache_write,
                output,
            });
            entry.ts_ms = ts_ms;
            if !model.is_empty() {
                entry.model = model;
            }
            entry.uncached_input = entry.uncached_input.max(uncached_input);
            entry.cache_read = entry.cache_read.max(cache_read);
            entry.cache_write = entry.cache_write.max(cache_write);
            entry.output = entry.output.max(output);
        }

        if !per_msg.is_empty() {
            source.sessions.insert(session_id.clone());
            for item in per_msg.into_values() {
                record_event(
                    buckets,
                    hourly,
                    since_ms,
                    until_ms,
                    since_day,
                    until_day,
                    UsageEventRecord {
                        ts_ms: item.ts_ms,
                        provider: "claude",
                        model: &item.model,
                        source_path: &home_str,
                        session_id: &session_id,
                        uncached_input: item.uncached_input,
                        cached_input: item.cache_read,
                        cache_creation: item.cache_write,
                        output: item.output,
                        reasoning: 0,
                    },
                );
            }
        }
    }
    source
}

fn merge_orca_native_usage_cache_files(
    user_data_dir: &Path,
    hourly: bool,
    since_day: &str,
    until_day: &str,
    already_scanned_providers: &HashSet<String>,
    buckets: &mut HashMap<String, BucketAccum>,
    sources: &mut Vec<SourceAccum>,
) {
    if hourly {
        // Orca's persisted `dailyAggregates` only hold day-granularity rollups.
        return;
    }
    let candidates = [
        ("codex", "orca-codex-usage.json", true),
        ("claude", "orca-claude-usage.json", false),
        ("opencode", "orca-opencode-usage.json", true),
        ("muse", "orca-muse-usage.json", false),
    ];

    for (provider, filename, input_includes_cached) in candidates {
        let path = user_data_dir.join(filename);
        if !path.is_file() {
            continue;
        }
        // Avoid double-counting if we already scanned Orca's Codex/Claude JSONL folders directly,
        // unless direct JSONL scan produced zero sessions for that provider.
        if already_scanned_providers.contains(provider) {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(doc) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(daily) = doc.get("dailyAggregates").and_then(Value::as_array) else {
            continue;
        };

        let source_str = path.to_string_lossy().into_owned();
        let mut src = SourceAccum {
            provider: provider.to_string(),
            home_path: source_str.clone(),
            scanned_files: 1,
            ..Default::default()
        };

        for (idx, row) in daily.iter().enumerate() {
            let Some(day) = row.get("day").and_then(Value::as_str) else {
                continue;
            };
            if day < since_day || day > until_day {
                continue;
            }
            // Only include rows attributed to an Orca worktree when `worktreeId` field exists.
            if let Some(wt) = row.get("worktreeId") {
                if wt.is_null() {
                    continue;
                }
            }
            let model = row
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or(provider);
            let raw_input = row.get("inputTokens").and_then(Value::as_u64).unwrap_or(0);
            let cached = row
                .get("cachedInputTokens")
                .or_else(|| row.get("cacheReadTokens"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let cache_write = row
                .get("cacheWriteInputTokens")
                .or_else(|| row.get("cacheWriteTokens"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let output = row.get("outputTokens").and_then(Value::as_u64).unwrap_or(0);
            let uncached = if input_includes_cached {
                raw_input.saturating_sub(cached)
            } else {
                raw_input.saturating_sub(0)
            };
            if uncached + cached + cache_write + output == 0 {
                continue;
            }
            let syn_sess = format!("{provider}-day-{day}-{idx}");
            src.sessions.insert(syn_sess.clone());
            let noon_ms = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(12, 0, 0))
                .and_then(|ndt| Local.from_local_datetime(&ndt).single())
                .map(|dt| dt.timestamp_millis())
                .unwrap_or_else(|| Utc::now().timestamp_millis());
            record_event(
                buckets,
                false,
                0,
                i64::MAX,
                since_day,
                until_day,
                UsageEventRecord {
                    ts_ms: noon_ms,
                    provider,
                    model,
                    source_path: &source_str,
                    session_id: &syn_sess,
                    uncached_input: uncached,
                    cached_input: cached.saturating_sub(if input_includes_cached {
                        cache_write
                    } else {
                        0
                    }),
                    cache_creation: cache_write,
                    output,
                    reasoning: 0,
                },
            );
        }
        if !src.sessions.is_empty() {
            sources.push(src);
        }
    }
}

pub fn compute_orca_usage_summary_at(
    user_data_dir: &Path,
    query: &T3CodeUsageQuery,
) -> Value {
    compute_orca_usage_summary_with_extras(user_data_dir, query, &[], &[])
}

pub fn compute_orca_usage_summary_with_extras(
    user_data_dir: &Path,
    query: &T3CodeUsageQuery,
    extra_codex_homes: &[PathBuf],
    extra_claude_homes: &[PathBuf],
) -> Value {
    let started = Instant::now();
    let days = normalize_range_days(query.range_days);
    let hourly = days <= 1;
    let now_utc = Utc::now();
    let now_local = now_utc.with_timezone(&Local);
    let time_zone = query
        .time_zone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("UTC");

    let until_day = query
        .until_day
        .as_deref()
        .map(str::trim)
        .filter(|s| s.len() == 10)
        .map(str::to_string)
        .unwrap_or_else(|| now_local.format("%Y-%m-%d").to_string());

    let since_day = query
        .since_day
        .as_deref()
        .map(str::trim)
        .filter(|s| s.len() == 10)
        .map(str::to_string)
        .unwrap_or_else(|| {
            let offset = if hourly { 1 } else { i64::from(days - 1) };
            (now_local - ChronoDuration::days(offset))
                .format("%Y-%m-%d")
                .to_string()
        });

    let until_ms = now_utc.timestamp_millis() + 60_000;
    let since_ms = if hourly {
        (now_utc - ChronoDuration::hours(24)).timestamp_millis()
    } else {
        (now_utc - ChronoDuration::days(i64::from(days) + 1)).timestamp_millis()
    };
    let cutoff_mtime_ms = since_ms - 86_400_000;

    let mut buckets: HashMap<String, BucketAccum> = HashMap::new();
    let mut sources: Vec<SourceAccum> = Vec::new();
    let mut seen_files: HashSet<PathBuf> = HashSet::new();

    // 1. Scan Cockpit-isolated Codex homes & Orca-managed Codex homes
    let mut codex_homes = Vec::new();
    if let Ok(entries) = fs::read_dir(user_data_dir.join("cockpit-providers").join("codex")) {
        for e in entries.flatten() {
            let h = e.path().join("cockpit-home");
            if h.is_dir() {
                codex_homes.push(h);
            }
        }
    }
    if let Ok(entries) = fs::read_dir(user_data_dir.join("codex-accounts")) {
        for e in entries.flatten() {
            if e.path().is_dir() {
                codex_homes.push(e.path());
            }
        }
    }
    let runtime_codex = user_data_dir.join("codex-runtime-home");
    if runtime_codex.is_dir() {
        codex_homes.push(runtime_codex);
    }
    for extra in extra_codex_homes {
        if extra.is_dir() && !codex_homes.contains(extra) {
            codex_homes.push(extra.clone());
        }
    }

    for home in codex_homes {
        let src = scan_codex_home(
            &home,
            hourly,
            since_ms,
            until_ms,
            &since_day,
            &until_day,
            cutoff_mtime_ms,
            &mut seen_files,
            &mut buckets,
        );
        if src.scanned_files > 0 || !src.sessions.is_empty() {
            sources.push(src);
        }
    }

    // 2. Scan Cockpit-isolated Claude homes & Orca-managed Claude profiles
    let mut claude_homes = Vec::new();
    if let Ok(entries) = fs::read_dir(user_data_dir.join("cockpit-providers").join("claudeAgent")) {
        for e in entries.flatten() {
            let h = e.path().join("claude-home");
            if h.is_dir() {
                claude_homes.push(h);
            }
        }
    }
    if let Ok(entries) = fs::read_dir(user_data_dir.join("claude-profiles")) {
        for e in entries.flatten() {
            let p = e.path();
            let candidate = if p.join("home").is_dir() {
                p.join("home")
            } else {
                p
            };
            if candidate.is_dir() {
                claude_homes.push(candidate);
            }
        }
    }
    for extra in extra_claude_homes {
        if extra.is_dir() && !claude_homes.contains(extra) {
            claude_homes.push(extra.clone());
        }
    }

    for home in claude_homes {
        let src = scan_claude_home(
            &home,
            hourly,
            since_ms,
            until_ms,
            &since_day,
            &until_day,
            cutoff_mtime_ms,
            &mut seen_files,
            &mut buckets,
        );
        if src.scanned_files > 0 || !src.sessions.is_empty() {
            sources.push(src);
        }
    }

    // 3. Supplement from Orca's own persisted usage snapshots (OpenCode / Muse / fallback Codex & Claude)
    let already_have: HashSet<String> = sources
        .iter()
        .filter(|s| !s.sessions.is_empty())
        .map(|s| s.provider.clone())
        .collect();
    merge_orca_native_usage_cache_files(
        user_data_dir,
        hourly,
        &since_day,
        &until_day,
        &already_have,
        &mut buckets,
        &mut sources,
    );

    let mut bucket_list: Vec<Value> = buckets
        .into_values()
        .map(|b| {
            let mut obj = json!({
                "day": b.day,
                "provider": b.provider,
                "model": b.model,
                "sourcePath": b.source_path,
                "totals": {
                    "uncachedInputTokens": b.uncached_input,
                    "cachedInputTokens": b.cached_input,
                    "cacheCreationTokens": b.cache_creation,
                    "outputTokens": b.output,
                    "reasoningTokens": b.reasoning,
                },
                "costUsd": b.cost_usd,
                "cacheSavingsUsd": b.cache_savings_usd,
                "categoryCostUsd": {
                    "input": b.cat_input_usd,
                    "cacheRead": b.cat_cache_read_usd,
                    "cacheWrite": b.cat_cache_write_usd,
                    "output": b.cat_output_usd,
                },
                "costSource": if b.unpriced_records == b.records { "unpriced" } else { "modelPriced" },
                "records": b.records,
                "unpricedRecords": b.unpriced_records,
                "sessions": b.session_ids.len().max(1),
            });
            if let Some(hs) = b.hour_start {
                obj["hourStart"] = Value::String(hs);
            }
            obj
        })
        .collect();
    bucket_list.sort_by(|a, b| {
        let ka = a
            .get("hourStart")
            .or_else(|| a.get("day"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let kb = b
            .get("hourStart")
            .or_else(|| b.get("day"))
            .and_then(Value::as_str)
            .unwrap_or("");
        ka.cmp(kb)
    });

    let source_list: Vec<Value> = sources
        .into_iter()
        .map(|s| {
            json!({
                "fingerprint": {
                    "hostId": "local",
                    "provider": s.provider,
                    "resolvedHomePath": s.home_path,
                    "volumeId": "local",
                },
                "status": "ok",
                "scannedFiles": s.scanned_files,
                "skippedFiles": 0,
                "malformedRecords": s.malformed_records,
                "distinctSessions": s.sessions.len(),
                "message": Value::Null,
                "refreshing": false,
            })
        })
        .collect();

    json!({
        "contractVersion": 1,
        "readAt": now_utc.to_rfc3339(),
        "timeZone": time_zone,
        "sinceDay": since_day,
        "untilDay": until_day,
        "buckets": bucket_list,
        "sources": source_list,
        "pricing": {
            "status": "fresh",
            "source": "cockpit-reference",
            "fetchedAt": now_utc.to_rfc3339(),
            "knownModels": 64,
        },
        "scanDurationMs": started.elapsed().as_millis() as u64,
        "accessRequests": [],
    })
}

pub async fn get_orca_usage_summary(query: T3CodeUsageQuery) -> Result<T3CodeUsageResponse, String> {
    let user_data_dir = default_user_data_dir()?;
    let state_dir = user_data_dir.to_string_lossy().into_owned();
    let days = normalize_range_days(query.range_days);

    if query.cache_only {
        let (orca_running, _, conn) = resolve_running_state(&user_data_dir);
        if let Some(cached) = read_cached_entry(days) {
            return Ok(T3CodeUsageResponse {
                instance_id: "__default__".to_string(),
                state_dir: cached.state_dir,
                t3_running: orca_running,
                live_connected: conn.is_some(),
                from_cache: true,
                fetched_at: Some(cached.fetched_at),
                summary: Some(cached.summary),
                error: None,
            });
        }
        return Ok(T3CodeUsageResponse {
            instance_id: "__default__".to_string(),
            state_dir,
            t3_running: orca_running,
            live_connected: conn.is_some(),
            from_cache: false,
            fetched_at: None,
            summary: None,
            error: None,
        });
    }

    let dir_clone = user_data_dir.clone();
    let state_dir_clone = state_dir.clone();
    tokio::task::spawn_blocking(move || {
        let (orca_running, _, _conn) = resolve_running_state(&dir_clone);
        let mut extra_codex = Vec::new();
        let mut extra_claude = Vec::new();
        if let Some(home) = dirs::home_dir() {
            let dot_codex = home.join(".codex");
            if dot_codex.is_dir() {
                extra_codex.push(dot_codex);
            }
            let dot_claude = home.join(".claude");
            if dot_claude.is_dir() {
                extra_claude.push(dot_claude);
            }
        }
        let summary = compute_orca_usage_summary_with_extras(
            &dir_clone,
            &query,
            &extra_codex,
            &extra_claude,
        );
        let fetched_at = Utc::now().timestamp_millis();
        save_cached_entry(
            days,
            CachedUsageEntry {
                state_dir: state_dir_clone.clone(),
                fetched_at,
                summary: summary.clone(),
            },
        );
        Ok(T3CodeUsageResponse {
            instance_id: "__default__".to_string(),
            state_dir: state_dir_clone,
            t3_running: orca_running,
            live_connected: true,
            from_cache: false,
            fetched_at: Some(fetched_at),
            summary: Some(summary),
            error: None,
        })
    })
    .await
    .map_err(|e| format!("扫描 Orca 用量统计失败: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_codex_and_claude_jsonl_transcripts_in_orca_user_data() {
        let temp = tempfile::tempdir().expect("tempdir");
        let user_data = temp.path();

        let codex_sess_dir = user_data
            .join("cockpit-providers/codex/b1/cockpit-home/sessions/2026/12/07");
        fs::create_dir_all(&codex_sess_dir).unwrap();
        let now_rfc = Utc::now().to_rfc3339();
        let codex_jsonl = format!(
            "{}\n{}\n",
            json!({
                "timestamp": now_rfc,
                "type": "turn_context",
                "payload": { "model": "gpt-5-codex" }
            }),
            json!({
                "timestamp": now_rfc,
                "type": "event_msg",
                "payload": {
                    "type": "token_count",
                    "info": {
                        "total_token_usage": {
                            "input_tokens": 10000,
                            "cached_input_tokens": 4000,
                            "output_tokens": 2000,
                            "reasoning_output_tokens": 500
                        }
                    }
                }
            })
        );
        fs::write(codex_sess_dir.join("rollout-test.jsonl"), codex_jsonl).unwrap();

        let claude_proj_dir =
            user_data.join("claude-profiles/prof-1/home/projects/demo-repo");
        fs::create_dir_all(&claude_proj_dir).unwrap();
        let claude_jsonl = format!(
            "{}\n",
            json!({
                "timestamp": now_rfc,
                "type": "assistant",
                "message": {
                    "id": "msg_01",
                    "model": "claude-sonnet-4-5",
                    "usage": {
                        "input_tokens": 3000,
                        "cache_read_input_tokens": 1500,
                        "cache_creation_input_tokens": 500,
                        "output_tokens": 1200
                    }
                }
            })
        );
        fs::write(claude_proj_dir.join("session-1.jsonl"), claude_jsonl).unwrap();

        let summary = compute_orca_usage_summary_at(
            user_data,
            &T3CodeUsageQuery {
                instance_id: None,
                range_days: 7,
                time_zone: Some("UTC".to_string()),
                since_day: None,
                until_day: None,
                since_time: None,
                until_time: None,
                provisional: false,
                cache_only: false,
            },
        );
        let buckets = summary["buckets"].as_array().expect("buckets");
        assert_eq!(buckets.len(), 2);
        let codex_b = buckets
            .iter()
            .find(|b| b["provider"] == json!("codex"))
            .expect("codex bucket");
        assert_eq!(codex_b["totals"]["uncachedInputTokens"], json!(6000));
        assert_eq!(codex_b["totals"]["cachedInputTokens"], json!(4000));
        assert_eq!(codex_b["totals"]["outputTokens"], json!(2000));

        let claude_b = buckets
            .iter()
            .find(|b| b["provider"] == json!("claude"))
            .expect("claude bucket");
        assert_eq!(claude_b["totals"]["uncachedInputTokens"], json!(3000));
        assert_eq!(claude_b["totals"]["cachedInputTokens"], json!(1500));
        assert_eq!(claude_b["totals"]["cacheCreationTokens"], json!(500));
        assert_eq!(claude_b["totals"]["outputTokens"], json!(1200));
        assert!(claude_b["costUsd"].as_f64().unwrap_or(0.0) > 0.0);
    }
}
