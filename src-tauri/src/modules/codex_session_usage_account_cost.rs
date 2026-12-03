pub(super) fn observe_direct_oauth_usage() -> Vec<(String, String, u32)> {
    use crate::modules::{account_usage_attribution::source_key, codex_account, process};

    let entries = process::collect_codex_process_entries();
    if entries.is_empty() {
        return Vec::new();
    }
    let Ok(instances) = collect_usage_instances() else {
        return Vec::new();
    };
    let accounts = codex_account::list_accounts();
    instances
        .into_iter()
        .filter_map(|instance| {
            let dir = &instance.data_dir;
            let path = if instance.id == DEFAULT_INSTANCE_ID {
                None
            } else {
                Some(dir.to_str()?)
            };
            let pid = process::resolve_codex_pid_from_entries(None, path, &entries)?;
            if !uses_direct_openai_profile(dir) {
                return None;
            }
            let owner = codex_account::oauth_account_id_for_runtime_snapshot(dir, &accounts)?;
            Some((source_key("codex", dir)?, owner, pid))
        })
        .collect()
}

fn uses_direct_openai_profile(dir: &Path) -> bool {
    let text = match fs::read_to_string(dir.join("config.toml")) {
        Ok(text) => text,
        Err(error) => return error.kind() == std::io::ErrorKind::NotFound,
    };
    let Ok(document) = text.parse::<toml_edit::Document>() else {
        return false;
    };
    if document.get("openai_base_url").is_some()
        || document.get("profile").is_some()
        || document
            .get("model_providers")
            .and_then(|providers| providers.get("openai"))
            .is_some()
    {
        return false;
    }
    document
        .get("model_provider")
        .is_none_or(|item| item.as_str() == Some("openai"))
}

pub(super) fn query_direct_account_window_stats(
    queries: &[crate::models::codex_local_access::CodexLocalAccessAccountWindowQuery],
) -> Result<Vec<crate::models::codex_local_access::CodexLocalAccessAccountWindowStats>, String> {
    use crate::models::codex_local_access::CodexLocalAccessAccountWindowStats;
    use crate::modules::{account_usage_attribution, codex_local_access};

    let spans = account_usage_attribution::snapshot("codex")?;
    if queries.is_empty() || spans.is_empty() {
        return Ok(Vec::new());
    }
    let store = SessionUsageStore::open_default()?;
    let instances = collect_usage_instances()?;
    let now = chrono::Utc::now().timestamp_millis();
    schedule_account_window_usage_sync();
    let by_instance: HashMap<_, _> = instances
        .iter()
        .filter_map(|instance| {
            let key = account_usage_attribution::source_key("codex", &instance.data_dir)?;
            Some((instance.id.as_str(), spans.get(&key)?))
        })
        .collect();
    if by_instance.is_empty() {
        return Ok(Vec::new());
    }
    let earliest = queries
        .iter()
        .map(|query| query.start_at)
        .min()
        .unwrap_or(now);
    let oldest_observation = by_instance
        .values()
        .filter_map(|spans| spans.first())
        .map(|span| span.from)
        .min()
        .unwrap_or(now);
    let earliest = earliest.max(oldest_observation).max(now - 8 * 86_400_000);
    let mut by_account = HashMap::<&str, Vec<_>>::new();
    let mut totals = Vec::with_capacity(queries.len());
    for query in queries {
        by_account
            .entry(query.account_id.as_str())
            .or_default()
            .push((query.start_at, query.end_at, totals.len()));
        totals.push(CodexLocalAccessAccountWindowStats {
            account_id: query.account_id.clone(),
            window_key: query.window_key.clone(),
            ..Default::default()
        });
    }
    let conn = store.open_conn()?;
    let mut statement = conn
        .prepare(&format!(
            "SELECT timestamp, instance_id, model, input_tokens, cached_input_tokens, output_tokens
         FROM ({}) WHERE timestamp >= ?1 AND timestamp <= ?2",
            usage_detail_source(),
        ))
        .map_err(|error| error.to_string())?;
    let mut rows = statement
        .query(params![earliest.div_euclid(1000), now.div_euclid(1000)])
        .map_err(|error| error.to_string())?;
    while let Some(row) = rows.next().map_err(|error| error.to_string())? {
        let timestamp = row
            .get::<_, i64>(0)
            .map_err(|error| error.to_string())?
            .saturating_mul(1000);
        let instance: String = row.get(1).map_err(|error| error.to_string())?;
        let Some(spans) = by_instance.get(instance.as_str()) else {
            continue;
        };
        let Some(owner) = account_usage_attribution::owner_at(spans, timestamp, timestamp + 999)
        else {
            continue;
        };
        let Some(windows) = by_account.get(owner) else {
            continue;
        };
        let model: String = row.get(2).map_err(|error| error.to_string())?;
        let tokens = |index| {
            row.get::<_, i64>(index)
                .map(|count| count.max(0) as u64)
                .map_err(|error| error.to_string())
        };
        let input = tokens(3usize)?;
        let cached = tokens(4usize)?.min(input);
        let output = tokens(5usize)?;
        let Some(cost) =
            codex_local_access::estimate_known_model_token_cost_usd(&model, input, cached, output)
        else {
            continue;
        };
        for &(start, end, index) in windows {
            if timestamp < start || timestamp > end {
                continue;
            }
            let total = &mut totals[index];
            total.request_count += 1;
            total.input_tokens = total.input_tokens.saturating_add(input);
            total.cached_tokens = total.cached_tokens.saturating_add(cached);
            total.output_tokens = total.output_tokens.saturating_add(output);
            total.total_tokens = total
                .total_tokens
                .saturating_add(input.saturating_add(output));
            total.estimated_cost_usd += cost;
        }
    }
    totals.retain(|total| total.request_count > 0);
    Ok(totals)
}

fn schedule_account_window_usage_sync() {
    static LAST_ATTEMPT: Mutex<Option<Instant>> = Mutex::new(None);
    if !crate::modules::process_memory::background_work_allowed() || is_recent_clean_sync(None) {
        return;
    }
    let Ok(mut last) = LAST_ATTEMPT.lock() else {
        return;
    };
    if last.is_some_and(|previous| previous.elapsed() < Duration::from_secs(60)) {
        return;
    }
    *last = Some(Instant::now());
    tauri::async_runtime::spawn_blocking(|| {
        let Ok(_sync) = sync_lock().try_lock() else {
            return;
        };
        let result = SessionUsageStore::open_default()
            .and_then(|store| store.sync(false, &collect_usage_instances()?));
        match result {
            Ok(result) => record_clean_sync(result.errors.is_empty() && result.deferred_files == 0),
            Err(error) => {
                crate::modules::logger::log_warn(&format!("[Codex Account Usage] {error}"))
            }
        }
    });
}
