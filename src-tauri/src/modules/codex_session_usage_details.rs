#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSessionUsageCursor {
    timestamp: i64,
    request_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSessionUsageRequest {
    request_id: String,
    timestamp: i64,
    instance_id: String,
    instance_name: String,
    session_id: String,
    session_title: String,
    model: String,
    project_path: String,
    input_tokens: u64,
    cached_input_tokens: u64,
    output_tokens: u64,
    estimated_cost_usd: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_response_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_generation_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tokens_per_second: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSessionUsagePage {
    rows: Vec<CodexSessionUsageRequest>,
    next_cursor: Option<CodexSessionUsageCursor>,
}

const USAGE_PROJECT_GROUP: &str = "COALESCE(project_key,'')";

fn usage_filters(
    query: &CodexSessionUsageQuery,
    projects_complete: bool,
) -> (String, Vec<rusqlite::types::Value>) {
    let mut conditions = String::from("WHERE 1=1");
    let mut params = Vec::new();
    for (operator, timestamp) in [(">=", query.from_timestamp), ("<=", query.to_timestamp)] {
        if let Some(timestamp) = timestamp {
            conditions.push_str(&format!(" AND timestamp {operator} ?"));
            params.push(timestamp.into());
        }
    }
    for (field, value) in [
        (
            "instance_id",
            query
                .instance_id
                .as_deref()
                .filter(|value| !value.is_empty()),
        ),
        (
            "model",
            query.model.as_deref().filter(|value| !value.is_empty()),
        ),
        (
            if query.project_key.as_deref() == Some("") {
                USAGE_PROJECT_GROUP
            } else {
                "project_key"
            },
            query.project_key.as_deref(),
        ),
        (
            "session_id",
            query
                .session_id
                .as_deref()
                .filter(|value| !value.is_empty()),
        ),
    ] {
        if let Some(value) = value {
            conditions.push_str(&format!(" AND {field} = ?"));
            params.push(value.to_owned().into());
        }
    }
    if let Some(session_id) = query
        .session_id
        .as_ref()
        .filter(|id| !id.is_empty() && projects_complete)
    {
        conditions.push_str(
            " AND file_path IN (SELECT file_path FROM session_usage_projects WHERE session_id=?)",
        );
        params.push(session_id.clone().into());
    }
    (conditions, params)
}

fn usage_detail_source() -> &'static str {
    "SELECT * FROM session_usage_events
        WHERE file_path NOT IN (SELECT file_path FROM session_rewrite_state WHERE phase>=1)
     UNION ALL SELECT * FROM session_rewrite_events
        WHERE file_path IN (SELECT file_path FROM session_rewrite_state WHERE phase>=1)"
}

pub fn query_session_usage_requests(
    query: CodexSessionUsageQuery,
    cursor: Option<CodexSessionUsageCursor>,
) -> Result<CodexSessionUsagePage, String> {
    let conn = SessionUsageStore::open_default()?.open_conn()?;
    conn.execute_batch("BEGIN")
        .map_err(|error| error.to_string())?;
    let mut page =
        query_usage_request_page(&conn, &query, cursor.as_ref(), &current_instance_names())?;
    attach_gateway_request_performance(&mut page.rows);
    Ok(page)
}

fn query_usage_request_page(
    conn: &Connection,
    query: &CodexSessionUsageQuery,
    cursor: Option<&CodexSessionUsageCursor>,
    instance_names: &HashMap<String, String>,
) -> Result<CodexSessionUsagePage, String> {
    const PAGE_SIZE: usize = 50;
    let (mut conditions, mut params) = usage_filters(query, usage_projects_complete(conn));
    if let Some(cursor) = cursor {
        conditions.push_str(" AND timestamp <= ? AND (timestamp,request_id) < (?,?)");
        params.extend([
            cursor.timestamp.into(),
            cursor.timestamp.into(),
            cursor.request_id.clone().into(),
        ]);
    }
    let sql = format!(
        "SELECT request_id,timestamp,instance_id,instance_name,session_id,session_title,model,
                project_path,input_tokens,cached_input_tokens,output_tokens
         FROM (
            SELECT r.*, COALESCE(p.session_title,'') AS session_title,
                   COALESCE(p.project_path,'') AS project_path,
                   p.project_key
            FROM ({source}) r LEFT JOIN session_usage_projects p USING(file_path)
         ) {conditions}
         ORDER BY timestamp DESC,request_id DESC LIMIT {limit}",
        source = usage_detail_source(),
        limit = PAGE_SIZE + 1,
    );
    let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(rusqlite::params_from_iter(params.iter()), |row| {
            let instance_id: String = row.get(2)?;
            let stored_name: String = row.get(3)?;
            let model: String = row.get(6)?;
            let input_tokens = row.get::<_, i64>(8)?.max(0) as u64;
            let cached_input_tokens = (row.get::<_, i64>(9)?.max(0) as u64).min(input_tokens);
            let output_tokens = row.get::<_, i64>(10)?.max(0) as u64;
            Ok(CodexSessionUsageRequest {
                request_id: row.get(0)?,
                timestamp: row.get(1)?,
                instance_name: instance_names
                    .get(&instance_id)
                    .cloned()
                    .unwrap_or(stored_name),
                instance_id,
                session_id: row.get(4)?,
                session_title: row.get(5)?,
                estimated_cost_usd:
                    crate::modules::codex_local_access::estimate_known_model_token_cost_usd(
                        &model,
                        input_tokens,
                        cached_input_tokens,
                        output_tokens,
                    ),
                model,
                project_path: row.get(7)?,
                input_tokens,
                cached_input_tokens,
                output_tokens,
                first_response_ms: None,
                output_generation_ms: None,
                tokens_per_second: None,
            })
        })
        .map_err(|error| error.to_string())?;
    let mut rows = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let next_cursor = if rows.len() > PAGE_SIZE {
        rows.pop();
        rows.last().map(|row| CodexSessionUsageCursor {
            timestamp: row.timestamp,
            request_id: row.request_id.clone(),
        })
    } else {
        None
    };
    Ok(CodexSessionUsagePage { rows, next_cursor })
}

#[derive(Debug, Clone)]
struct GatewayPerformanceCandidate {
    timestamp_ms: i64,
    output_tokens: u64,
    first_response_ms: Option<u64>,
    output_generation_ms: Option<u64>,
    used: bool,
}

fn compute_request_tokens_per_second(
    output_tokens: u64,
    output_generation_ms: Option<u64>,
) -> Option<f64> {
    let generation_ms = output_generation_ms?;
    if output_tokens < 100 || generation_ms < 100 {
        return None;
    }
    let rate = output_tokens as f64 / (generation_ms as f64 / 1000.0);
    rate.is_finite().then_some(rate)
}

fn attach_gateway_request_performance(rows: &mut [CodexSessionUsageRequest]) {
    if rows.is_empty() {
        return;
    }
    let Ok(data_dir) = account::get_data_dir() else {
        return;
    };
    let db_path = data_dir.join("codex_local_access_logs.sqlite");
    if !db_path.is_file() {
        return;
    }
    let Ok(conn) = Connection::open_with_flags(
        &db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return;
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(50));
    attach_gateway_request_performance_from_conn(&conn, rows);
}

fn attach_gateway_request_performance_from_conn(
    conn: &Connection,
    rows: &mut [CodexSessionUsageRequest],
) {
    let session_ids: Vec<String> = rows
        .iter()
        .map(|row| row.session_id.trim())
        .filter(|id| !id.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if session_ids.is_empty() {
        return;
    }

    let min_ts_ms = rows
        .iter()
        .filter(|row| row.timestamp > 0)
        .map(|row| row.timestamp.saturating_mul(1000))
        .min()
        .unwrap_or(0)
        .saturating_sub(120_000);
    let max_ts_ms = rows
        .iter()
        .filter(|row| row.timestamp > 0)
        .map(|row| row.timestamp.saturating_mul(1000))
        .max()
        .unwrap_or(i64::MAX / 2)
        .saturating_add(120_000);

    let placeholders = (3..session_ids.len() + 3)
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(",");
    let lookup_ready = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master
              WHERE type='table' AND name='request_session_lookup')",
            [],
            |row| row.get::<_, bool>(0),
        )
        .unwrap_or(false);

    // Keep lookup matches on the session index and bound the historical
    // fallback by the summary timestamp index. A nonempty lookup is authoritative.
    let (indexed_matches, fallback_join, fallback_filter) = if lookup_ready {
        (
            format!(
                "SELECT l.effective_session_id AS session_id, s.timestamp, s.data_json, s.dispatched
                 FROM request_session_lookup l
                 JOIN request_display_summaries s ON s.request_id = l.request_id
                 WHERE l.effective_session_id COLLATE NOCASE IN ({placeholders})
                 UNION ALL"
            ),
            "LEFT JOIN request_session_lookup l ON l.request_id = s.request_id",
            "AND NULLIF(l.effective_session_id, '') IS NULL",
        )
    } else {
        (String::new(), "", "")
    };
    let sql = format!(
        "SELECT session_id, timestamp,
                COALESCE(json_extract(data_json,'$.outputTokens'), 0),
                json_extract(data_json,'$.firstResponseMs'),
                json_extract(data_json,'$.outputGenerationMs'),
                json_extract(data_json,'$.accountId'),json_extract(data_json,'$.acpGenerationMs')
         FROM (
            {indexed_matches}
            SELECT s.client_thread_id AS session_id, s.timestamp, s.data_json, s.dispatched
            FROM request_display_summaries s {fallback_join}
            WHERE s.client_thread_id COLLATE NOCASE IN ({placeholders}) {fallback_filter}
         )
         WHERE timestamp BETWEEN ?1 AND ?2
           AND dispatched = 1
           AND json_valid(data_json)
           AND COALESCE(json_extract(data_json,'$.success'), 0) = 1
         ORDER BY timestamp DESC LIMIT 1024"
    );

    let params = [min_ts_ms.into(), max_ts_ms.into()]
        .into_iter()
        .chain(session_ids.into_iter().map(rusqlite::types::Value::from));

    let mut candidates_by_session: HashMap<String, Vec<GatewayPerformanceCandidate>> =
        HashMap::new();
    if let Ok(mut stmt) = conn.prepare(&sql) {
        if let Ok(mapped) = stmt.query_map(rusqlite::params_from_iter(params), |row| {
            let session_id: String = row.get(0)?;
            let timestamp_ms: i64 = row.get(1)?;
            let output_tokens = row.get::<_, i64>(2).unwrap_or(0).max(0) as u64;
            let first_response_ms = row
                .get::<_, Option<i64>>(3)
                .ok()
                .flatten()
                .filter(|v| *v > 0)
                .map(|v| v as u64);
            let output_generation_ms = crate::modules::codex_request_summary::paired_generation_ms(
                row.get::<_, Option<String>>(5)?.as_deref(),
                row.get::<_, Option<i64>>(4)?, row.get::<_, Option<i64>>(6)?,
            )
                .filter(|v| *v > 0)
                .map(|v| v as u64);
            Ok((
                session_id.to_ascii_lowercase(),
                GatewayPerformanceCandidate {
                    timestamp_ms,
                    output_tokens,
                    first_response_ms,
                    output_generation_ms,
                    used: false,
                },
            ))
        }) {
            for item in mapped.flatten() {
                if item.1.first_response_ms.is_some() || item.1.output_generation_ms.is_some() {
                    candidates_by_session
                        .entry(item.0)
                        .or_default()
                        .push(item.1);
                }
            }
        }
    }

    if candidates_by_session.is_empty() {
        return;
    }

    for row in rows.iter_mut() {
        let key = row.session_id.trim().to_ascii_lowercase();
        let Some(candidates) = candidates_by_session.get_mut(&key) else {
            continue;
        };
        let row_ts_ms = row.timestamp.saturating_mul(1000);
        let best_idx = candidates
            .iter()
            .enumerate()
            .filter(|(_, candidate)| {
                !candidate.used && (candidate.timestamp_ms - row_ts_ms).abs() <= 120_000
            })
            .min_by_key(|(_, candidate)| {
                let token_diff = candidate.output_tokens.abs_diff(row.output_tokens);
                let time_diff = (candidate.timestamp_ms - row_ts_ms).unsigned_abs();
                (token_diff > 0, token_diff, time_diff)
            })
            .map(|(idx, _)| idx);

        if let Some(idx) = best_idx {
            let candidate = &mut candidates[idx];
            candidate.used = true;
            row.first_response_ms = candidate.first_response_ms;
            // A Codex rollout can report just the last inference while the
            // gateway has a whole ACP prompt. Never divide across scopes.
            if candidate.output_tokens == row.output_tokens {
                row.output_generation_ms = candidate.output_generation_ms;
                row.tokens_per_second = compute_request_tokens_per_second(
                    row.output_tokens, candidate.output_generation_ms,
                );
            }
        }
    }
}

fn known_usage_cost(model: &str, row: &CodexSessionUsageBreakdownRow) -> Option<f64> {
    crate::modules::codex_local_access::estimate_known_model_token_cost_usd(
        model,
        row.input_tokens,
        row.cached_input_tokens,
        row.output_tokens,
    )
}

fn usage_options(rows: &[CodexSessionUsageBreakdownRow]) -> Vec<CodexSessionUsageInstanceOption> {
    rows.iter()
        .map(|row| CodexSessionUsageInstanceOption {
            id: row.key.clone(),
            name: row.label.clone(),
        })
        .collect()
}

fn usage_filter_options(
    conn: &Connection,
    query: &CodexSessionUsageQuery,
    source: &str,
) -> Result<
    (
        Vec<CodexSessionUsageInstanceOption>,
        Vec<CodexSessionUsageInstanceOption>,
    ),
    String,
> {
    let (conditions, params) = usage_filters(query, false);
    let scope = format!("SELECT * FROM ({source}) {conditions}");
    let models = format!(
        "SELECT model,model FROM ({scope}) GROUP BY model
         ORDER BY SUM(input_tokens)+SUM(output_tokens) DESC, model"
    );
    let projects = format!(
        "SELECT COALESCE(p.project_key,''),COALESCE(MAX(p.project_path),'')
         FROM ({scope}) s LEFT JOIN session_usage_projects p USING(file_path)
         GROUP BY COALESCE(p.project_key,'')
         ORDER BY SUM(s.input_tokens)+SUM(s.output_tokens) DESC, COALESCE(p.project_key,'')"
    );
    let read = |sql: &str| -> Result<Vec<CodexSessionUsageInstanceOption>, String> {
        let mut stmt = conn.prepare(sql).map_err(|error| error.to_string())?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(params.iter()), |row| {
                Ok(CodexSessionUsageInstanceOption {
                    id: row.get(0)?,
                    name: row.get(1)?,
                })
            })
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<_, _>>()
            .map_err(|error| error.to_string())
    };
    Ok((read(&models)?, read(&projects)?))
}

#[cfg(test)]
mod codex_session_usage_details_tests {
    use super::*;

    const SESSION_ID: &str = "0195a10e-1b23-7c45-8d67-89ab0123cdef";

    fn assert_gateway_performance(
        client_thread_id: Option<&str>,
        lookup_session_id: Option<&str>,
        session_id: &str,
    ) {
        let conn = Connection::open_in_memory().unwrap();
        crate::modules::codex_request_summary::ensure_schema(&conn).unwrap();
        conn.execute_batch(
            "CREATE TABLE request_session_lookup (
                request_id TEXT PRIMARY KEY, effective_session_id TEXT COLLATE NOCASE NOT NULL
             );
             CREATE INDEX idx_request_session_lookup
                ON request_session_lookup(effective_session_id COLLATE NOCASE,request_id);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO request_display_summaries
                (request_id, timestamp, api_key_id, client_instance_id, client_thread_id, dispatched, data_json)
             VALUES ('gateway-request', 1000500, '', '', ?1, 1, ?2)",
            rusqlite::params![
                client_thread_id,
                r#"{"success":true,"outputTokens":200,"firstResponseMs":500,"outputGenerationMs":1000}"#,
            ],
        )
        .unwrap();
        if let Some(lookup_session_id) = lookup_session_id {
            conn.execute(
                "INSERT INTO request_session_lookup VALUES ('gateway-request', ?1)",
                [lookup_session_id],
            )
            .unwrap();
        }
        let mut rows = [CodexSessionUsageRequest {
            request_id: "usage-request".to_owned(),
            timestamp: 1000,
            instance_id: String::new(),
            instance_name: String::new(),
            session_id: session_id.to_owned(),
            session_title: String::new(),
            model: String::new(),
            project_path: String::new(),
            input_tokens: 0,
            cached_input_tokens: 0,
            output_tokens: 200,
            estimated_cost_usd: None,
            first_response_ms: None,
            output_generation_ms: None,
            tokens_per_second: None,
        }];
        attach_gateway_request_performance_from_conn(&conn, &mut rows);
        assert_eq!(rows[0].first_response_ms, Some(500));
        assert_eq!(rows[0].output_generation_ms, Some(1000));
        assert_eq!(rows[0].tokens_per_second, Some(200.0));

        rows[0].output_tokens = 180;
        rows[0].output_generation_ms = None;
        rows[0].tokens_per_second = None;
        attach_gateway_request_performance_from_conn(&conn, &mut rows);
        assert_eq!(rows[0].output_generation_ms, None);
        assert_eq!(rows[0].tokens_per_second, None);
    }

    #[test]
    fn finds_lookup_session_without_client_thread() {
        assert_gateway_performance(Some(""), Some(SESSION_ID), SESSION_ID);
    }

    #[test]
    fn matches_session_ids_case_insensitively() {
        assert_gateway_performance(None, Some(&SESSION_ID.to_ascii_uppercase()), SESSION_ID);
        assert_gateway_performance(Some(SESSION_ID), None, &SESSION_ID.to_ascii_uppercase());
    }

    #[test]
    fn falls_back_to_client_thread_before_lookup_backfill() {
        assert_gateway_performance(Some(SESSION_ID), None, SESSION_ID);
        assert_gateway_performance(Some(SESSION_ID), Some(""), SESSION_ID);
    }
}
