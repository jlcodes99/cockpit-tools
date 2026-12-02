//! CLI session merger and single-conversation context & execution audit engine.
//!
//! - Merges `~/.gemini/antigravity-cli` telemetry into the primary `ScanResult`
//!   without double-counting shared session IDs.
//! - Parses `transcript.jsonl` and resolved turns on demand when a conversation detail
//!   modal is opened to surface context window pressure, compaction (`CHECKPOINT`)
//!   events, tool call breakdown, command executions, file reads/edits, and subagent spawns.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::models::resolve_model_context_limit;
use super::scanner::{decode_workspace_uris, UNASSIGNED_WORKSPACE_KEY};
use super::types::{
    ChildConversationRef, ClientSourceKind, ConversationContextAudit, ConversationKind,
    DataSourceKind, ScanResult, ToolCallSummary, TurnUsageRecord,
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
    let file = std::fs::File::open(transcript_path).ok()?;
    use std::io::{BufRead, BufReader};
    let reader = BufReader::new(file);

    for line_res in reader.lines().take(48) {
        let Ok(line) = line_res else {
            continue;
        };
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

/// Merges a scanned `antigravity-cli` result into the primary desktop `ScanResult`
/// with zero double-counting of conversation IDs.
pub fn merge_cli_scan_into_primary(primary: &mut ScanResult, cli_scan: ScanResult) {
    primary.cli_data_dir = Some(cli_scan.data_dir.clone());
    for (k, v) in cli_scan.dynamic_enum_map {
        primary.dynamic_enum_map.entry(k).or_insert(v);
    }

    let mut added_cli = 0usize;
    let mut adopted_cli_usage = 0usize;
    for mut conv in cli_scan.conversations {
        if let Some(&idx) = primary.index_by_id.get(&conv.summary.conversation_id) {
            // Same ID on both sides: count the shared usage only once. But when the
            // desktop entry carries nothing but a summary (zero actual usage) while the
            // CLI side holds the real telemetry, adopt the CLI usage instead of
            // dropping it behind an `Unknown / 0` row.
            let existing_is_summary_only =
                primary.conversations[idx].summary.data_source == DataSourceKind::SummaryOnly;
            let cli_has_usage = conv.summary.data_source != DataSourceKind::SummaryOnly;
            if existing_is_summary_only && cli_has_usage {
                let cli_summary = conv.summary.clone();
                let existing = &mut primary.conversations[idx].summary;
                existing.data_source = cli_summary.data_source;
                existing.primary_model_id = cli_summary.primary_model_id.clone();
                existing.primary_model_display_name =
                    cli_summary.primary_model_display_name.clone();
                existing.models = cli_summary.models.clone();
                existing.model_display_names = cli_summary.model_display_names.clone();
                existing.turn_count = cli_summary.turn_count;
                existing.step_count = cli_summary.step_count;
                existing.exact_turn_count = cli_summary.exact_turn_count;
                existing.estimated_turn_count = cli_summary.estimated_turn_count;
                existing.exact = cli_summary.exact;
                existing.estimated = cli_summary.estimated;
                existing.estimated_cost_usd = cli_summary.estimated_cost_usd;
                existing.cache_savings_usd = cli_summary.cache_savings_usd;
                existing.client_source = ClientSourceKind::Cli;
                adopted_cli_usage += 1;
            }
            continue;
        }
        conv.summary.client_source = ClientSourceKind::Cli;
        if conv.summary.workspace_path.is_empty() {
            let tr_path = cli_scan
                .data_dir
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
        added_cli += 1;
        primary.conversations.push(conv);
    }

    if added_cli > 0 || adopted_cli_usage > 0 {
        primary.scan.cli_sessions_found = added_cli + adopted_cli_usage;
        primary.scan.total_db_files = primary
            .scan
            .total_db_files
            .saturating_add(cli_scan.scan.total_db_files);
        primary.scan.brain_dirs_found = primary
            .scan
            .brain_dirs_found
            .saturating_add(cli_scan.scan.brain_dirs_found);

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
        if let Ok(content) = std::fs::read_to_string(&tr_path) {
            let mut planner_count = 0usize;
            let mut subagent_calls_in_tr = 0usize;

            for raw_line in content.lines() {
                let line = raw_line.trim();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::antigravity_token_usage::types::{
        DataSourceKind, EstimatedTokenTotals, ExactTokenTotals, ScanMetadata, ScannedConversation,
        TurnEstimatedTotals,
    };
    use std::path::PathBuf;

    fn make_scan(dir: &str, convs: Vec<ScannedConversation>) -> ScanResult {
        let mut index_by_id = HashMap::new();
        for (idx, c) in convs.iter().enumerate() {
            index_by_id.insert(c.summary.conversation_id.clone(), idx);
        }
        ScanResult {
            scan: ScanMetadata {
                data_dir: dir.to_string(),
                data_dir_exists: true,
                scanned_at: "2026-12-03T00:00:00.000Z".to_string(),
                scan_duration_ms: 1,
                total_db_files: convs.len(),
                cache_hits: 0,
                cache_misses: convs.len(),
                rpc_cache_sessions_found: 0,
                brain_dirs_found: 0,
                cli_sessions_found: 0,
                warnings: Vec::new(),
            },
            data_dir: PathBuf::from(dir),
            cli_data_dir: None,
            dynamic_enum_map: HashMap::new(),
            conversations: convs,
            index_by_id,
        }
    }

    fn make_conv(id: &str, data_source: DataSourceKind, total_tokens: u64) -> ScannedConversation {
        ScannedConversation {
            summary: ConversationSummaryItem {
                conversation_id: id.to_string(),
                title: id.to_string(),
                display_title: id.to_string(),
                preview: String::new(),
                kind: ConversationKind::Main,
                client_source: ClientSourceKind::Desktop,
                has_swarm_children: false,
                agent_name: String::new(),
                parent_conversation_id: String::new(),
                parent_title: String::new(),
                nesting_depth: 0,
                workspace_uri: String::new(),
                workspace_path: String::new(),
                workspace_name: String::new(),
                project_id: String::new(),
                status: String::new(),
                created_at: None,
                last_modified_time: "2026-12-03T00:00:00.000Z".to_string(),
                step_count: 3,
                turn_count: 2,
                exact_turn_count: 2,
                estimated_turn_count: 0,
                primary_model_id: "gemini-4-carbon-high".to_string(),
                primary_model_display_name: "Gemini 4 Carbon (High)".to_string(),
                models: vec!["gemini-4-carbon-high".to_string()],
                model_display_names: vec!["Gemini 4 Carbon (High)".to_string()],
                data_source,
                exact: ExactTokenTotals {
                    total_tokens,
                    ..Default::default()
                },
                estimated: EstimatedTokenTotals::default(),
                estimated_cost_usd: 0.0,
                cache_savings_usd: 0.0,
            },
            last_modified_ms: None,
            created_at_ms: None,
            model_hint: None,
            model_breakdown: Vec::new(),
            turn_groups: Vec::new(),
            children: Vec::new(),
        }
    }

    #[test]
    fn merge_adopts_cli_usage_when_desktop_entry_is_summary_only() {
        // Desktop only has a summary for c1 (zero usage); the CLI side holds the
        // real telemetry for c1 plus an additional c2 session.
        let mut primary = make_scan(
            "/tmp/antigravity",
            vec![make_conv("c1", DataSourceKind::SummaryOnly, 0)],
        );
        let cli_scan = make_scan(
            "/tmp/antigravity-cli",
            vec![
                make_conv("c1", DataSourceKind::SqliteDb, 500),
                make_conv("c2", DataSourceKind::SqliteDb, 42),
            ],
        );

        merge_cli_scan_into_primary(&mut primary, cli_scan);

        assert_eq!(primary.conversations.len(), 2);
        let c1 = &primary.conversations[primary.index_by_id["c1"]].summary;
        assert_eq!(c1.exact.total_tokens, 500);
        assert_eq!(c1.data_source, DataSourceKind::SqliteDb);
        assert_eq!(c1.client_source, ClientSourceKind::Cli);
        assert_eq!(c1.turn_count, 2);
        assert_eq!(c1.step_count, 3);
        let c2 = &primary.conversations[primary.index_by_id["c2"]].summary;
        assert_eq!(c2.exact.total_tokens, 42);
        assert_eq!(c2.client_source, ClientSourceKind::Cli);
        assert_eq!(primary.scan.cli_sessions_found, 2);
    }

    #[test]
    fn merge_dedupes_when_both_sides_have_real_usage() {
        let mut primary = make_scan(
            "/tmp/antigravity",
            vec![make_conv("c1", DataSourceKind::SqliteDb, 700)],
        );
        let cli_scan = make_scan(
            "/tmp/antigravity-cli",
            vec![make_conv("c1", DataSourceKind::SqliteDb, 700)],
        );

        merge_cli_scan_into_primary(&mut primary, cli_scan);

        assert_eq!(primary.conversations.len(), 1);
        let c1 = &primary.conversations[0].summary;
        assert_eq!(c1.exact.total_tokens, 700);
        assert_eq!(c1.client_source, ClientSourceKind::Desktop);
        assert_eq!(primary.scan.cli_sessions_found, 0);
    }

    #[test]
    fn audits_transcript_compaction_tools_and_peak_context() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let conv_id = "conv-audit-1";
        let logs_dir = tmp
            .path()
            .join("brain")
            .join(conv_id)
            .join(".system_generated")
            .join("logs");
        std::fs::create_dir_all(&logs_dir).unwrap();
        let tr_path = logs_dir.join("transcript.jsonl");
        std::fs::write(
            &tr_path,
            concat!(
                r#"{"step_index":0,"type":"USER_INPUT","content":"hello"}"#,
                "\n",
                r#"{"step_index":1,"type":"PLANNER_RESPONSE","tool_calls":[{"name":"read_file","args":{"Path":"/repo/src/main.rs"}},{"name":"run_command","args":{"CommandLine":"cargo test"}}]}"#,
                "\n",
                r#"{"step_index":2,"type":"CHECKPOINT","content":"compacted"}"#,
                "\n",
                r#"{"step_index":"2","type":"CONTEXT_COMPACTION"}"#,
                "\n",
                r#"{"type":"CHECKPOINT"}"#,
                "\n",
                r#"{"step_index":3,"type":"PLANNER_RESPONSE","tool_calls":[{"name":"edit_file","args":{"Path":"/repo/src/main.rs"}}]}"#,
                "\n"
            ),
        )
        .unwrap();

        let turns = vec![TurnUsageRecord {
            step_index: 1,
            timestamp: None,
            model_id: "gemini-4-hydrogen-xhigh".to_string(),
            model_display_name: "Gemini 4 Hydrogen (XHigh)".to_string(),
            raw_model_enum: None,
            response_model: None,
            api_provider: "Google Gemini".to_string(),
            is_exact: true,
            source: DataSourceKind::TranscriptJsonl,
            status: 0,
            exact: ExactTokenTotals {
                input_tokens: 28_000,
                output_tokens: 1_000,
                thinking_tokens: 500,
                cache_read_tokens: 100_000,
                cache_write_tokens: 0,
                total_tokens: 129_500,
            },
            estimated: TurnEstimatedTotals::default(),
            estimated_cost_usd: 0.0235,
            cache_savings_usd: 0.045,
            message_id: None,
        }];

        let audit = build_conversation_context_audit(
            tmp.path(),
            conv_id,
            "gemini-4-hydrogen-xhigh",
            &turns,
            0,
        );
        assert_eq!(audit.peak_context_tokens, 128_000);
        assert_eq!(audit.context_limit_tokens, 256_000);
        assert_eq!(audit.peak_context_percent, 50.0);
        assert_eq!(audit.user_prompt_count, 1);
        assert_eq!(audit.compaction_count, 2);
        assert_eq!(audit.compaction_steps, vec![2]);
        assert_eq!(audit.tool_call_count, 3);
        assert_eq!(audit.command_execution_count, 1);
        assert_eq!(audit.file_read_count, 1);
        assert_eq!(audit.file_edit_count, 1);
        assert_eq!(audit.active_files, vec!["/repo/src/main.rs".to_string()]);
    }
}
