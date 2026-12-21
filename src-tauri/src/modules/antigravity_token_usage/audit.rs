//! CLI session merger and single-conversation context & execution audit engine.
//!
//! - Merges `~/.gemini/antigravity-cli` telemetry into the primary `ScanResult`
//!   without double-counting shared session IDs.
//! - Parses `transcript.jsonl` and resolved turns on demand when a conversation detail
//!   modal is opened to surface context window pressure, compaction (`CHECKPOINT`)
//!   events, tool call breakdown, command executions, file reads/edits, and subagent spawns.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::jsonl::JsonlReader;
use super::models::{format_model_display_name, resolve_model_context_limit};
use super::pricing::estimate_exact_cost_usd_at;
use super::scanner::{decode_workspace_uris, UNASSIGNED_WORKSPACE_KEY};
use super::types::{
    ChildConversationRef, ClientSourceKind, ConversationContextAudit, ConversationKind,
    ConversationModelSlice, DataSourceKind, ExactTokenTotals, ScanResult, ScannedConversation,
    ToolCallSummary, TurnUsageRecord,
};

/// Resolves the companion `~/.gemini/antigravity-cli` directory when `data_dir` points
/// to `~/.gemini/antigravity` (or has a sibling `antigravity-cli` folder).
pub fn resolve_companion_cli_data_dir(primary_data_dir: &Path) -> Option<PathBuf> {
    let dir_name = primary_data_dir.file_name()?.to_str()?;
    if !dir_name.eq_ignore_ascii_case("antigravity") {
        return None;
    }
    let candidate = primary_data_dir.parent()?.join("antigravity-cli");
    candidate.is_dir().then_some(candidate)
}

/// Attempts to infer a workspace path from a conversation's `transcript.jsonl`
/// when `conversation_summaries.db` is absent (common in `antigravity-cli` sessions).
pub fn infer_workspace_from_transcript(transcript_path: &Path) -> Option<(String, String, String)> {
    let mut reader = JsonlReader::open(transcript_path).ok()?;

    for _ in 0..48 {
        let Some(line) = reader.next_line().ok()? else {
            break;
        };
        let Some(line) = line.text else { continue };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Check for workspace path / file paths in early lines
        if let Ok(obj) = serde_json::from_str::<serde_json::Value>(trimmed) {
            for key in ["workspacePath", "workspace_path", "cwd", "workingDirectory"] {
                if let Some(p) = obj.get(key).and_then(|v| v.as_str()).map(str::trim) {
                    if !p.is_empty() {
                        let ws = decode_workspace_uris(p);
                        if ws.workspace_key != UNASSIGNED_WORKSPACE_KEY {
                            return Some((ws.workspace_uri, ws.workspace_path, ws.workspace_name));
                        }
                    }
                }
            }
            if let Some(arr) = obj.get("workspacePaths").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(p) = item.as_str().map(str::trim) {
                        if !p.is_empty() {
                            let ws = decode_workspace_uris(p);
                            if ws.workspace_key != UNASSIGNED_WORKSPACE_KEY {
                                return Some((
                                    ws.workspace_uri,
                                    ws.workspace_path,
                                    ws.workspace_name,
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

fn sub_assign_exact(dst: &mut ExactTokenTotals, delta: &ExactTokenTotals) {
    dst.input_tokens = dst.input_tokens.saturating_sub(delta.input_tokens);
    dst.output_tokens = dst.output_tokens.saturating_sub(delta.output_tokens);
    dst.thinking_tokens = dst.thinking_tokens.saturating_sub(delta.thinking_tokens);
    dst.cache_read_tokens = dst
        .cache_read_tokens
        .saturating_sub(delta.cache_read_tokens);
    dst.cache_write_tokens = dst
        .cache_write_tokens
        .saturating_sub(delta.cache_write_tokens);
    dst.total_tokens = dst.total_tokens.saturating_sub(delta.total_tokens);
}

fn deduplicate_companion_conversation(
    conv: &mut ScannedConversation,
    seen: &mut HashSet<(u64, u64)>,
) {
    let mut local = HashSet::new();
    if conv
        .exact_turn_refs
        .iter()
        .all(|r| !seen.contains(&r.msg_hash) && local.insert(r.msg_hash))
    {
        seen.extend(conv.exact_turn_refs.iter().map(|r| r.msg_hash));
        return;
    }

    let old_models: Vec<(String, String)> = conv
        .model_breakdown
        .iter()
        .map(|s| (s.model_id.clone(), s.api_provider.clone()))
        .collect();

    // Distinct raw model keys can resolve to the same canonical bucket. Coalesce
    // them before subtracting duplicate refs, otherwise `find` could debit a
    // different raw-model group and saturate at zero instead of removing the turn.
    let mut groups = HashMap::<_, super::types::ResolvedTurnGroup>::new();
    for group in conv.turn_groups.drain(..) {
        let key = (
            group.minute_slot,
            group.model_id.clone(),
            group.api_provider.clone(),
        );
        match groups.entry(key) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(group);
            }
            std::collections::hash_map::Entry::Occupied(mut entry) => {
                let merged = entry.get_mut();
                merged.max_ts_ms = merged.max_ts_ms.max(group.max_ts_ms);
                merged.exact_turn_count += group.exact_turn_count;
                merged.estimated_turn_count += group.estimated_turn_count;
                merged.exact.add_assign(&group.exact);
                merged.estimated.input_tokens += group.estimated.input_tokens;
                merged.estimated.output_tokens += group.estimated.output_tokens;
                merged.estimated.total_tokens += group.estimated.total_tokens;
            }
        }
    }
    conv.turn_groups = groups.into_values().collect();
    conv.turn_groups.sort_by(|a, b| {
        (a.minute_slot, &a.model_id, &a.api_provider).cmp(&(
            b.minute_slot,
            &b.model_id,
            &b.api_provider,
        ))
    });

    let mut kept_refs = Vec::with_capacity(conv.exact_turn_refs.len());
    let mut dropped: Vec<(Option<i64>, String, String, ExactTokenTotals)> = Vec::new();
    let mut kept_model_ids: Vec<String> = Vec::with_capacity(conv.exact_turn_refs.len());
    let mut kept_max_ts_by_bucket: HashMap<(Option<i64>, String, String), i64> = HashMap::new();

    for r in conv.exact_turn_refs.drain(..) {
        let Some((model_id, api_provider)) = old_models.get(r.model_slice_idx) else {
            continue;
        };
        let minute_slot = r.ts_ms.map(|ms| ms.div_euclid(60_000));
        if seen.insert(r.msg_hash) {
            if let Some(ms) = r.ts_ms {
                kept_max_ts_by_bucket
                    .entry((minute_slot, model_id.clone(), api_provider.clone()))
                    .and_modify(|prev| *prev = (*prev).max(ms))
                    .or_insert(ms);
            }
            kept_model_ids.push(model_id.clone());
            kept_refs.push(r);
        } else {
            dropped.push((r.ts_ms, model_id.clone(), api_provider.clone(), r.exact));
        }
    }

    for (ts_ms, model_id, api_provider, exact) in dropped {
        let minute_slot = ts_ms.map(|ms| ms.div_euclid(60_000));
        if let Some(g) = conv.turn_groups.iter_mut().find(|g| {
            g.exact_turn_count > 0
                && g.minute_slot == minute_slot
                && g.model_id == model_id
                && g.api_provider == api_provider
        }) {
            g.exact_turn_count = g.exact_turn_count.saturating_sub(1);
            sub_assign_exact(&mut g.exact, &exact);
            if g.estimated_turn_count == 0 {
                g.max_ts_ms = kept_max_ts_by_bucket
                    .get(&(minute_slot, model_id, api_provider))
                    .copied();
            }
        }
    }
    conv.turn_groups
        .retain(|g| g.exact_turn_count > 0 || g.estimated_turn_count > 0);

    let mut conv_exact = ExactTokenTotals::default();
    let mut exact_turn_count = 0usize;
    let mut estimated_turn_count = 0usize;
    let mut slices_by_model: HashMap<String, ConversationModelSlice> = HashMap::new();

    for g in &conv.turn_groups {
        let group_turns = g.exact_turn_count + g.estimated_turn_count;
        let slice = slices_by_model
            .entry(g.model_id.clone())
            .or_insert_with(|| ConversationModelSlice {
                model_id: g.model_id.clone(),
                model_display_name: g.model_display_name.clone(),
                api_provider: g.api_provider.clone(),
                turn_count: 0,
                exact: ExactTokenTotals::default(),
                estimated_total_tokens: 0,
                estimated_cost_usd: 0.0,
                cache_savings_usd: 0.0,
            });
        slice.turn_count += group_turns;
        if g.exact_turn_count > 0 {
            exact_turn_count += g.exact_turn_count;
            conv_exact.add_assign(&g.exact);
            slice.exact.add_assign(&g.exact);
            let (c, s) = estimate_exact_cost_usd_at(&g.model_id, &g.exact, g.max_ts_ms);
            slice.estimated_cost_usd += c;
            slice.cache_savings_usd += s;
        }
        if g.estimated_turn_count > 0 {
            estimated_turn_count += g.estimated_turn_count;
            slice.estimated_total_tokens = slice
                .estimated_total_tokens
                .saturating_add(g.estimated.total_tokens);
        }
    }

    let mut model_breakdown: Vec<ConversationModelSlice> = slices_by_model.into_values().collect();
    let mut conv_cost_usd = 0.0f64;
    let mut conv_savings_usd = 0.0f64;
    for slice in &mut model_breakdown {
        slice.estimated_cost_usd = (slice.estimated_cost_usd * 10_000.0).round() / 10_000.0;
        slice.cache_savings_usd = (slice.cache_savings_usd * 10_000.0).round() / 10_000.0;
        conv_cost_usd += slice.estimated_cost_usd;
        conv_savings_usd += slice.cache_savings_usd;
    }
    model_breakdown.sort_by(|a, b| {
        b.exact
            .total_tokens
            .cmp(&a.exact.total_tokens)
            .then_with(|| b.estimated_total_tokens.cmp(&a.estimated_total_tokens))
            .then_with(|| b.turn_count.cmp(&a.turn_count))
            .then_with(|| a.model_id.cmp(&b.model_id))
    });

    let slice_idx_by_model: HashMap<&str, usize> = model_breakdown
        .iter()
        .enumerate()
        .map(|(i, s)| (s.model_id.as_str(), i))
        .collect();
    for (r, m_id) in kept_refs.iter_mut().zip(kept_model_ids.iter()) {
        if let Some(&new_idx) = slice_idx_by_model.get(m_id.as_str()) {
            r.model_slice_idx = new_idx;
        }
    }
    conv.exact_turn_refs = kept_refs;

    if !model_breakdown.is_empty() {
        conv.summary.primary_model_id = model_breakdown[0].model_id.clone();
        conv.summary.primary_model_display_name = model_breakdown[0].model_display_name.clone();
        conv.summary.models = model_breakdown.iter().map(|s| s.model_id.clone()).collect();
        conv.summary.model_display_names = model_breakdown
            .iter()
            .map(|s| s.model_display_name.clone())
            .collect();
    } else {
        conv.summary.primary_model_id = "unknown".to_string();
        conv.summary.primary_model_display_name = format_model_display_name("unknown");
        conv.summary.models.clear();
        conv.summary.model_display_names.clear();
    }

    conv.model_breakdown = model_breakdown;
    conv.summary.exact = conv_exact;
    conv.summary.exact_turn_count = exact_turn_count;
    conv.summary.estimated_turn_count = estimated_turn_count;
    conv.summary.turn_count = exact_turn_count + estimated_turn_count;
    conv.summary.estimated_cost_usd = (conv_cost_usd * 10_000.0).round() / 10_000.0;
    conv.summary.cache_savings_usd = (conv_savings_usd * 10_000.0).round() / 10_000.0;
}

/// Keep the most complete copy of each conversation. Inputs must come from
/// `scan_for_merge`; call `finalize_companion_scan` after merging all roots.
pub(super) fn merge_companion_scan(
    primary: &mut ScanResult,
    companion: ScanResult,
    source: ClientSourceKind,
) {
    let is_cli = source == ClientSourceKind::Cli;
    let data_dir: std::sync::Arc<Path> = companion.data_dir.into();
    for (k, v) in companion.dynamic_enum_map {
        primary.dynamic_enum_map.entry(k).or_insert(v);
    }

    for mut conv in companion.conversations {
        let existing_index = primary
            .index_by_id
            .get(&conv.summary.conversation_id)
            .copied();
        if let Some(index) = existing_index {
            let existing = &primary.conversations[index].summary;
            let candidate = &conv.summary;
            // Both copies can already contain usage (e.g. T3 account switches).
            // Compare evidence rather than only upgrading a zero-usage summary.
            let evidence = |summary: &super::types::ConversationSummaryItem| {
                (
                    summary.exact_turn_count,
                    summary.turn_count,
                    summary.step_count,
                    summary.data_source != DataSourceKind::SummaryOnly,
                )
            };
            if evidence(candidate) <= evidence(existing) {
                continue;
            }
            if candidate.title.is_empty() && !existing.title.is_empty() {
                conv.summary.title.clone_from(&existing.title);
                conv.summary
                    .display_title
                    .clone_from(&existing.display_title);
            }
            if conv.summary.preview.is_empty() {
                conv.summary.preview.clone_from(&existing.preview);
            }
        }
        if is_cli {
            conv.summary.client_source = ClientSourceKind::Cli;
        }
        if is_cli && conv.summary.workspace_path.is_empty() {
            let tr_path = data_dir
                .join("brain")
                .join(&conv.summary.conversation_id)
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            if tr_path.is_file() {
                if let Some((uri, path, name)) = infer_workspace_from_transcript(&tr_path) {
                    conv.summary.workspace_uri = uri;
                    conv.summary.workspace_path = path;
                    conv.summary.workspace_name = name;
                }
            }
        }
        primary
            .companion_data_dirs
            .insert(conv.summary.conversation_id.clone(), data_dir.clone());
        if let Some(index) = existing_index {
            primary.conversations[index] = conv;
        } else {
            // One slot per chat can mean hundreds of roots. Only the ID lookup
            // is needed between merges; sort and link children once at the end.
            primary.index_by_id.insert(
                conv.summary.conversation_id.clone(),
                primary.conversations.len(),
            );
            primary.conversations.push(conv);
        }
    }

    if !is_cli {
        primary
            .scan
            .instance_data_dirs
            .push(data_dir.to_string_lossy().into_owned());
    }
    // A CLI-only installation is still a usable source even when the desktop
    // root is missing. Diagnostics describe every scanned root, not just rows added.
    if primary.scan.discovery_error.is_none() {
        primary.scan.discovery_error = companion.scan.discovery_error.clone();
    }
    primary.scan.data_dir_exists |= companion.scan.data_dir_exists;
    primary.scan.total_db_files += companion.scan.total_db_files;
    primary.scan.brain_dirs_found += companion.scan.brain_dirs_found;
    primary.scan.cache_hits += companion.scan.cache_hits;
    primary.scan.cache_misses += companion.scan.cache_misses;
    primary.scan.rpc_cache_sessions_found += companion.scan.rpc_cache_sessions_found;
    primary.scan.scan_duration_ms += companion.scan.scan_duration_ms;
    primary.scan.warnings.extend(
        companion
            .scan
            .warnings
            .into_iter()
            .map(|warning| format!("{}: {warning}", data_dir.display())),
    );
}

/// Select all source copies first, then assign each response to exactly one
/// conversation. This also recomputes ownership after a source disappears.
pub(super) fn finalize_companion_scan(primary: &mut ScanResult) {
    primary.scan.cli_sessions_found = primary
        .conversations
        .iter()
        .filter(|conv| conv.summary.client_source == ClientSourceKind::Cli)
        .count();
    primary.conversations.sort_by(|a, b| {
        let key = |conv: &ScannedConversation| {
            let has_parent = !conv.summary.parent_conversation_id.is_empty();
            let latest = conv.turn_groups.iter().filter_map(|g| g.max_ts_ms).max();
            (
                conv.summary.nesting_depth.max(usize::from(has_parent)),
                has_parent,
                conv.created_at_ms.unwrap_or(i64::MAX),
                latest.or(conv.last_modified_ms).unwrap_or(i64::MAX),
            )
        };
        key(a)
            .cmp(&key(b))
            .then_with(|| a.summary.conversation_id.cmp(&b.summary.conversation_id))
    });
    primary.seen_message_hashes.clear();
    for conv in &mut primary.conversations {
        deduplicate_companion_conversation(conv, &mut primary.seen_message_hashes);
    }
    rebuild_conversation_index(primary);
}

fn rebuild_conversation_index(primary: &mut ScanResult) {
    // Rebuild parent-child references across merged conversations
    let mut children_map: HashMap<String, Vec<ChildConversationRef>> = HashMap::new();
    for c in &primary.conversations {
        if !c.summary.parent_conversation_id.is_empty() {
            children_map
                .entry(c.summary.parent_conversation_id.clone())
                .or_default()
                .push(ChildConversationRef {
                    conversation_id: c.summary.conversation_id.clone(),
                    title: c.summary.display_title.clone(),
                    agent_name: c.summary.agent_name.clone(),
                    kind: c.summary.kind,
                    exact_total_tokens: c.summary.exact.total_tokens,
                    estimated_total_tokens: c.summary.estimated.total_tokens,
                });
        }
    }
    for kids in children_map.values_mut() {
        kids.sort_by(|a, b| {
            b.exact_total_tokens
                .cmp(&a.exact_total_tokens)
                .then_with(|| b.estimated_total_tokens.cmp(&a.estimated_total_tokens))
                .then_with(|| a.conversation_id.cmp(&b.conversation_id))
        });
    }
    for c in &mut primary.conversations {
        c.children.clear();
        if let Some(kids) = children_map.remove(&c.summary.conversation_id) {
            if kids.iter().any(|k| k.kind == ConversationKind::Swarm) {
                c.summary.has_swarm_children = true;
            }
            c.children = kids;
        }
    }

    primary.conversations.sort_by(|a, b| {
        b.summary
            .last_modified_time
            .cmp(&a.summary.last_modified_time)
            .then_with(|| a.summary.conversation_id.cmp(&b.summary.conversation_id))
    });
    primary.index_by_id.clear();
    for (idx, c) in primary.conversations.iter().enumerate() {
        primary
            .index_by_id
            .insert(c.summary.conversation_id.clone(), idx);
    }
}

/// Builds a deep context & execution audit for a single conversation from its resolved turns
/// and `transcript.jsonl` (if available on disk).
pub fn build_conversation_context_audit(
    root_dir: &Path,
    conversation_id: &str,
    primary_model_id: &str,
    turns: &[TurnUsageRecord],
    children_count: usize,
) -> ConversationContextAudit {
    let context_limit_tokens = resolve_model_context_limit(primary_model_id);

    // Peak and latest context window size from per-turn prompt + cache tokens:
    // Each turn's context footprint reaching the model is `input_tokens + cache_read_tokens + cache_write_tokens`.
    let mut peak_context_tokens = 0u64;
    let mut latest_context_tokens = 0u64;

    for turn in turns {
        let ctx = if turn.is_exact {
            turn.exact
                .input_tokens
                .saturating_add(turn.exact.cache_read_tokens)
                .saturating_add(turn.exact.cache_write_tokens)
        } else {
            turn.estimated.input_tokens
        };
        if ctx > 0 {
            latest_context_tokens = ctx;
            if ctx > peak_context_tokens {
                peak_context_tokens = ctx;
            }
        }
    }

    let tr_path = root_dir
        .join("brain")
        .join(conversation_id)
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl");

    let mut user_prompt_count = 0usize;
    let mut assistant_turn_count = turns.len();
    let mut tool_call_count = 0usize;
    let mut command_execution_count = 0usize;
    let mut file_read_count = 0usize;
    let mut file_edit_count = 0usize;
    let mut subagent_spawn_count = children_count;
    let mut compaction_steps = BTreeSet::new();
    let mut unplaced_compactions = 0usize;
    let mut tool_counts: HashMap<String, usize> = HashMap::new();
    let mut active_files: Vec<String> = Vec::new();
    let mut seen_files: HashSet<String> = HashSet::new();

    if tr_path.is_file() {
        if let Ok(mut reader) = JsonlReader::open(&tr_path) {
            let mut planner_count = 0usize;
            let mut subagent_calls_in_tr = 0usize;

            while let Ok(Some(raw_line)) = reader.next_line() {
                let Some(line) = raw_line.text else { continue };
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let Ok(obj) = serde_json::from_str::<serde_json::Value>(line) else {
                    continue;
                };
                let step_type = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");

                match step_type {
                    "USER_INPUT" | "USER_MESSAGE" => {
                        user_prompt_count += 1;
                    }
                    "CHECKPOINT" | "CONTEXT_COMPACTION" => {
                        let step = obj.get("step_index").and_then(|value| {
                            value
                                .as_u64()
                                .and_then(|index| usize::try_from(index).ok())
                                .or_else(|| value.as_str()?.trim().parse::<usize>().ok())
                        });
                        if let Some(step) = step {
                            compaction_steps.insert(step);
                        } else {
                            unplaced_compactions += 1;
                        }
                    }
                    "PLANNER_RESPONSE" => {
                        planner_count += 1;
                        if let Some(tcs) = obj.get("tool_calls").and_then(|v| v.as_array()) {
                            for tc in tcs {
                                let name = tc
                                    .get("name")
                                    .or_else(|| tc.get("tool_name"))
                                    .and_then(|v| v.as_str())
                                    .map(str::trim)
                                    .unwrap_or("");
                                if name.is_empty() {
                                    continue;
                                }
                                tool_call_count += 1;
                                *tool_counts.entry(name.to_string()).or_insert(0) += 1;

                                match name {
                                    "run_command" => command_execution_count += 1,
                                    "read_file" | "view_file" => file_read_count += 1,
                                    "edit_file" | "write_file" => file_edit_count += 1,
                                    "invoke_subagent" | "swarm" => subagent_calls_in_tr += 1,
                                    _ => {}
                                }

                                if let Some(args) = tc.get("args").or_else(|| tc.get("arguments")) {
                                    for path_key in ["Path", "path", "TargetFile", "file_path"] {
                                        if let Some(p) = args.get(path_key).and_then(|v| v.as_str())
                                        {
                                            let clean = p.trim();
                                            if !clean.is_empty()
                                                && active_files.len() < 12
                                                && seen_files.insert(clean.to_string())
                                            {
                                                active_files.push(clean.to_string());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }

            if planner_count > assistant_turn_count {
                assistant_turn_count = planner_count;
            }
            if subagent_calls_in_tr > subagent_spawn_count {
                subagent_spawn_count = subagent_calls_in_tr;
            }
        }
    }

    let mut top_tools: Vec<ToolCallSummary> = tool_counts
        .into_iter()
        .map(|(tool_name, count)| ToolCallSummary { tool_name, count })
        .collect();
    top_tools.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.tool_name.cmp(&b.tool_name))
    });
    top_tools.truncate(8);

    let peak_context_percent = if context_limit_tokens > 0 && peak_context_tokens > 0 {
        (((peak_context_tokens as f64 / context_limit_tokens as f64) * 1000.0).round() / 10.0)
            .min(100.0)
    } else {
        0.0
    };

    ConversationContextAudit {
        peak_context_tokens,
        latest_context_tokens,
        context_limit_tokens,
        peak_context_percent,
        user_prompt_count,
        assistant_turn_count,
        tool_call_count,
        command_execution_count,
        file_read_count,
        file_edit_count,
        subagent_spawn_count,
        compaction_count: compaction_steps.len() + unplaced_compactions,
        compaction_steps: compaction_steps.into_iter().collect(),
        top_tools,
        active_files,
    }
}
