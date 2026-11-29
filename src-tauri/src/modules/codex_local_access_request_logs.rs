// Codex Local Access：Request log database, usage statistics and repricing workers。
#[cfg(test)]
#[path = "codex_request_summary_writer_tests.rs"]
mod request_summary_writer_tests;
include!("codex_local_access_log_maintenance.rs");
include!("codex_local_access_window_stats.rs");
// 通过 include! 保持原 modules::codex_local_access 作用域和私有调用关系。
fn request_kind_to_db_value(request_kind: CodexLocalAccessRequestKind) -> &'static str {
    match request_kind {
        CodexLocalAccessRequestKind::Text => "text",
        CodexLocalAccessRequestKind::ImageGeneration => "image_generation",
        CodexLocalAccessRequestKind::ImageEdit => "image_edit",
        CodexLocalAccessRequestKind::Other => "other",
    }
}

fn request_kind_from_db_value(value: &str) -> CodexLocalAccessRequestKind {
    match value.trim() {
        "text" => CodexLocalAccessRequestKind::Text,
        "image_generation" => CodexLocalAccessRequestKind::ImageGeneration,
        "image_edit" => CodexLocalAccessRequestKind::ImageEdit,
        _ => CodexLocalAccessRequestKind::Other,
    }
}

fn gateway_mode_to_db_value(gateway_mode: CodexLocalAccessGatewayMode) -> &'static str {
    match gateway_mode {
        CodexLocalAccessGatewayMode::Legacy => "legacy",
        CodexLocalAccessGatewayMode::Sidecar => "sidecar",
        CodexLocalAccessGatewayMode::Native => "native",
    }
}

fn gateway_mode_from_db_value(value: &str) -> Option<CodexLocalAccessGatewayMode> {
    match value.trim() {
        "legacy" => Some(CodexLocalAccessGatewayMode::Legacy),
        "sidecar" => Some(CodexLocalAccessGatewayMode::Sidecar),
        "native" => Some(CodexLocalAccessGatewayMode::Native),
        _ => None,
    }
}

fn migrate_legacy_gateway_mode(collection: &mut CodexLocalAccessCollection) -> bool {
    let changed = collection.gateway_mode != CodexLocalAccessGatewayMode::Native
        || !collection.native_gateway_default_migrated;
    collection.gateway_mode = CodexLocalAccessGatewayMode::Native;
    collection.native_gateway_default_migrated = true;
    changed
}

fn bool_to_db_value(value: bool) -> i64 {
    if value {
        1
    } else {
        0
    }
}

fn request_logs_input_characters_select(conn: &Connection) -> Result<&'static str, String> {
    request_logs_has_column(conn, "input_text_characters")
        .map(|exists| if exists { "input_text_characters" } else { "NULL AS input_text_characters" })
        .map_err(|error| error.to_string())
}

fn local_access_log_event_key(event: &CodexLocalAccessUsageEvent) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    let mut feed = |value: &str| {
        for byte in value.as_bytes() {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x100000001b3);
    };
    feed(&event.timestamp.to_string());
    feed(event.request_id.as_str());
    feed(event.account_id.as_str());
    feed(event.email.as_str());
    feed(event.api_key_id.as_str());
    feed(event.api_key_label.as_str());
    feed(event.model_id.as_str());
    feed(
        event
            .gateway_mode
            .map(gateway_mode_to_db_value)
            .unwrap_or_default(),
    );
    feed(request_kind_to_db_value(event.request_kind));
    feed(if event.success { "1" } else { "0" });
    feed(event.error_category.as_str());
    feed(&event.latency_ms.to_string());
    feed(&event.input_tokens.to_string());
    feed(&event.output_tokens.to_string());
    feed(&event.total_tokens.to_string());
    feed(&event.cached_tokens.to_string());
    feed(&event.reasoning_tokens.to_string());
    format!("{hash:016x}")
}

fn local_access_logs_db_sidecar_paths(path: &Path) -> Vec<PathBuf> {
    let raw = path.to_string_lossy();
    vec![
        PathBuf::from(format!("{}-wal", raw)),
        PathBuf::from(format!("{}-shm", raw)),
    ]
}

fn is_recoverable_logs_db_error(error: &SqliteError) -> bool {
    let message = error.to_string().to_ascii_lowercase();
    message.contains("file is not a database")
        || message.contains("not a database")
        || message.contains("database disk image is malformed")
        || message.contains("database disk image is corrupt")
}

fn quarantine_local_access_logs_db(
    path: &Path,
    error: &SqliteError,
) -> Result<Option<PathBuf>, String> {
    let backup_path = crate::modules::atomic_write::quarantine_file(path, "invalid-sqlite")?;
    for sidecar_path in local_access_logs_db_sidecar_paths(path) {
        if let Err(sidecar_error) =
            crate::modules::atomic_write::quarantine_file(&sidecar_path, "invalid-sqlite")
        {
            logger::log_codex_api_warn(&format!(
                "API 服务日志数据库 sidecar 隔离失败，已忽略: path={}, error={}",
                sidecar_path.display(),
                sidecar_error
            ));
        }
    }
    logger::log_codex_api_warn(&format!(
        "API 服务日志数据库异常，已隔离并准备重建: path={}, backup={}, error={}",
        path.display(),
        backup_path
            .as_ref()
            .map(|item| item.display().to_string())
            .unwrap_or_else(|| "-".to_string()),
        error
    ));
    Ok(backup_path)
}

fn request_logs_output_generation_select(conn: &Connection) -> Result<&'static str, String> {
    request_logs_has_column(conn, "output_generation_ms")
        .map(|present| {
            if present {
                "output_generation_ms"
            } else {
                "NULL AS output_generation_ms"
            }
        })
        .map_err(|error| format!("检查输出计时列失败: {error}"))
}

// Keep the evidence source and raw value; do not normalize default to standard.
fn recorded_service_tier_value(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn request_logs_service_tier_evidence_select(conn: &Connection) -> Result<String, String> {
    ["requested_service_tier", "response_service_tier"]
        .into_iter()
        .map(|column| {
            request_logs_has_column(conn, column)
                .map(|present| {
                    if present { column.to_string() } else { format!("'' AS {column}") }
                })
                .map_err(|error| format!("检查 API 服务日志 {column} 列失败: {error}"))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|columns| columns.join(", "))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RequestLogsSchemaState {
    MissingTable,
    MissingServiceTier,
    HasServiceTier,
}

fn create_request_logs_table(
    conn: &Connection,
    include_service_tier_column: bool,
) -> Result<(), SqliteError> {
    let service_tier_column = if include_service_tier_column {
        "\n            service_tier TEXT NOT NULL DEFAULT '',"
    } else {
        ""
    };
    let create_table_sql = format!(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        CREATE TABLE IF NOT EXISTS request_logs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            event_key TEXT NOT NULL UNIQUE,
            timestamp INTEGER NOT NULL,
            request_id TEXT NOT NULL DEFAULT '',
            account_id TEXT NOT NULL DEFAULT '',
            official_account_id TEXT NOT NULL DEFAULT '',
            email TEXT NOT NULL DEFAULT '',
            api_key_id TEXT NOT NULL DEFAULT '',
            api_key_label TEXT NOT NULL DEFAULT '',
            client_instance_id TEXT NOT NULL DEFAULT '',
            proxy_route_json TEXT NOT NULL DEFAULT '',
            model_id TEXT NOT NULL DEFAULT '',
            requested_model TEXT NOT NULL DEFAULT '',
            upstream_model TEXT NOT NULL DEFAULT '',
            gateway_mode TEXT NOT NULL DEFAULT '',
            request_kind TEXT NOT NULL DEFAULT 'other',{service_tier_column}
            turn_state_length INTEGER,
            turn_state_class TEXT NOT NULL DEFAULT '',
            success INTEGER NOT NULL DEFAULT 0,
            http_status INTEGER,
            error_category TEXT NOT NULL DEFAULT '',
            error_message TEXT NOT NULL DEFAULT '',
            latency_ms INTEGER NOT NULL DEFAULT 0,
            first_response_ms INTEGER,
            output_generation_ms INTEGER,
            input_text_characters INTEGER,
            input_tokens INTEGER NOT NULL DEFAULT 0,
            output_tokens INTEGER NOT NULL DEFAULT 0,
            total_tokens INTEGER NOT NULL DEFAULT 0,
            cached_tokens INTEGER NOT NULL DEFAULT 0,
            reasoning_tokens INTEGER NOT NULL DEFAULT 0,
            token_breakdown_json TEXT NOT NULL DEFAULT '',
            estimated_cost_usd REAL NOT NULL DEFAULT 0,
            model_pricing_version INTEGER NOT NULL DEFAULT 1,
            input_usd_per_million REAL NOT NULL DEFAULT 0,
            output_usd_per_million REAL NOT NULL DEFAULT 0,
            cached_input_usd_per_million REAL
        );
        "#
    );
    conn.execute_batch(create_table_sql.as_str())?;
    Ok(())
}

fn open_local_access_logs_db_once(
    path: &Path,
    include_service_tier_column: bool,
) -> Result<Connection, SqliteError> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(LOCAL_ACCESS_LOGS_DB_BUSY_TIMEOUT)?;
    create_request_logs_table(&conn, include_service_tier_column)?;
    ensure_request_connection_sources(&conn)?;
    create_overload_attempt_table(&conn)?;
    ensure_request_logs_column(&conn, "event_key", "event_key TEXT NOT NULL DEFAULT ''")?;
    ensure_request_logs_column(&conn, "request_id", "request_id TEXT NOT NULL DEFAULT ''")?;
    ensure_request_logs_column(&conn, "account_id", "account_id TEXT NOT NULL DEFAULT ''")?;
    ensure_request_logs_column(
        &conn,
        "official_account_id",
        "official_account_id TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_request_logs_column(&conn, "email", "email TEXT NOT NULL DEFAULT ''")?;
    ensure_request_logs_column(&conn, "api_key_id", "api_key_id TEXT NOT NULL DEFAULT ''")?;
    ensure_request_logs_column(
        &conn,
        "api_key_label",
        "api_key_label TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_request_logs_column(
        &conn,
        "client_instance_id",
        "client_instance_id TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_request_logs_column(
        &conn,
        "proxy_route_json",
        "proxy_route_json TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_request_logs_column(&conn, "model_id", "model_id TEXT NOT NULL DEFAULT ''")?;
    ensure_request_logs_column(
        &conn,
        "requested_model",
        "requested_model TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_request_logs_column(
        &conn,
        "upstream_model",
        "upstream_model TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_request_logs_column(
        &conn,
        "gateway_mode",
        "gateway_mode TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_request_logs_column(
        &conn,
        "request_kind",
        "request_kind TEXT NOT NULL DEFAULT 'other'",
    )?;
    if include_service_tier_column {
        ensure_request_logs_column(
            &conn,
            "service_tier",
            "service_tier TEXT NOT NULL DEFAULT ''",
        )?;
    }
    ensure_request_logs_column(
        &conn,
        "reasoning_effort",
        "reasoning_effort TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_request_logs_column(&conn, "turn_state_length", "turn_state_length INTEGER")?;
    ensure_request_logs_column(
        &conn,
        "turn_state_class",
        "turn_state_class TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_request_logs_column(&conn, "success", "success INTEGER NOT NULL DEFAULT 0")?;
    ensure_request_logs_column(&conn, "http_status", "http_status INTEGER")?;
    ensure_request_logs_column(
        &conn,
        "error_category",
        "error_category TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_request_logs_column(
        &conn,
        "error_message",
        "error_message TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_request_logs_column(&conn, "latency_ms", "latency_ms INTEGER NOT NULL DEFAULT 0")?;
    ensure_request_logs_column(&conn, "first_response_ms", "first_response_ms INTEGER")?;
    ensure_request_logs_column(
        &conn,
        "output_generation_ms",
        "output_generation_ms INTEGER",
    )?;
    ensure_request_logs_column(&conn, "input_text_characters", "input_text_characters INTEGER")?;
    ensure_request_logs_column(
        &conn,
        "input_tokens",
        "input_tokens INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_request_logs_column(
        &conn,
        "output_tokens",
        "output_tokens INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_request_logs_column(
        &conn,
        "total_tokens",
        "total_tokens INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_request_logs_column(
        &conn,
        "cached_tokens",
        "cached_tokens INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_request_logs_column(
        &conn,
        "reasoning_tokens",
        "reasoning_tokens INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_request_logs_column(
        &conn,
        "token_breakdown_json",
        "token_breakdown_json TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_request_logs_column(
        &conn,
        "estimated_cost_usd",
        "estimated_cost_usd REAL NOT NULL DEFAULT 0",
    )?;
    ensure_request_logs_column(
        &conn,
        "model_pricing_version",
        "model_pricing_version INTEGER NOT NULL DEFAULT 1",
    )?;
    ensure_request_logs_column(
        &conn,
        "input_usd_per_million",
        "input_usd_per_million REAL NOT NULL DEFAULT 0",
    )?;
    ensure_request_logs_column(
        &conn,
        "output_usd_per_million",
        "output_usd_per_million REAL NOT NULL DEFAULT 0",
    )?;
    ensure_request_logs_column(
        &conn,
        "cached_input_usd_per_million",
        "cached_input_usd_per_million REAL",
    )?;
    conn.execute_batch(
        r#"
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_timestamp
            ON request_logs(timestamp DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_input_text
            ON request_logs(timestamp, account_id, model_id, api_key_id, input_text_characters)
            WHERE input_text_characters IS NOT NULL;
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_model
            ON request_logs(model_id, timestamp DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_model_id
            ON request_logs(model_id, id);
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_account
            ON request_logs(account_id, timestamp DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_official_account
            ON request_logs(official_account_id, timestamp DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_email
            ON request_logs(email, timestamp DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_api_key
            ON request_logs(api_key_id, timestamp DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_client_instance
            ON request_logs(client_instance_id, timestamp DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_gateway_mode
            ON request_logs(gateway_mode, timestamp DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_kind
            ON request_logs(request_kind, timestamp DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_success
            ON request_logs(success, timestamp DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_error
            ON request_logs(error_category, timestamp DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_local_access_logs_request_id
            ON request_logs(request_id, timestamp DESC);
        "#,
    )?;
    REQUEST_USAGE_ROLLUP.ensure(&conn)?;
    Ok(conn)
}

fn ensure_request_logs_column(
    conn: &Connection,
    column_name: &str,
    column_definition: &str,
) -> Result<(), SqliteError> {
    if !request_logs_has_column(conn, column_name)? {
        conn.execute(
            format!("ALTER TABLE request_logs ADD COLUMN {column_definition}").as_str(),
            [],
        )?;
    }
    Ok(())
}

fn request_logs_has_column(conn: &Connection, column_name: &str) -> Result<bool, SqliteError> {
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info('request_logs') WHERE name = ?1",
        params![column_name],
        |row| row.get(0),
    )?;
    Ok(exists != 0)
}

fn request_logs_table_exists(conn: &Connection) -> Result<bool, SqliteError> {
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'request_logs'",
        [],
        |row| row.get(0),
    )?;
    Ok(exists != 0)
}

fn request_logs_has_service_tier_column(conn: &Connection) -> Result<bool, SqliteError> {
    request_logs_has_column(conn, "service_tier")
}

fn inspect_request_logs_schema_state() -> Result<RequestLogsSchemaState, String> {
    let path = local_access_logs_db_path()?;
    if !path.exists() {
        return Ok(RequestLogsSchemaState::MissingTable);
    }
    let conn = Connection::open(&path)
        .map_err(|e| format!("打开 API 服务日志数据库以检查 schema 失败: {}", e))?;
    if !request_logs_table_exists(&conn)
        .map_err(|e| format!("检查 API 服务日志 request_logs 表失败: {}", e))?
    {
        return Ok(RequestLogsSchemaState::MissingTable);
    }
    if request_logs_has_service_tier_column(&conn)
        .map_err(|e| format!("检查 API 服务日志 service_tier 列失败: {}", e))?
    {
        return Ok(RequestLogsSchemaState::HasServiceTier);
    }
    Ok(RequestLogsSchemaState::MissingServiceTier)
}

fn open_local_access_logs_db_with_schema_unlocked(
    include_service_tier_column: bool,
) -> Result<Connection, String> {
    let path = local_access_logs_db_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建 API 服务日志目录失败: {}", e))?;
    }
    match open_local_access_logs_db_once(&path, include_service_tier_column) {
        Ok(conn) => Ok(conn),
        Err(error) if is_recoverable_logs_db_error(&error) => {
            quarantine_local_access_logs_db(&path, &error)?;
            open_local_access_logs_db_once(&path, include_service_tier_column)
                .map_err(|e| format!("重建 API 服务日志数据库失败: {}", e))
        }
        Err(error) => Err(format!("打开 API 服务日志数据库失败: {}", error)),
    }
}

fn open_local_access_logs_db_with_schema(
    include_service_tier_column: bool,
) -> Result<Connection, String> {
    let _write_guard = lock_local_access_logs_db_write()?;
    open_local_access_logs_db_with_schema_unlocked(include_service_tier_column)
}

fn open_local_access_logs_db() -> Result<Connection, String> {
    open_local_access_logs_db_with_schema(true)
}

fn open_local_access_logs_db_with_schema_for_write(
    include_service_tier_column: bool,
) -> Result<(std::sync::MutexGuard<'static, ()>, Connection), String> {
    let write_guard = lock_local_access_logs_db_write()?;
    let conn = open_local_access_logs_db_with_schema_unlocked(include_service_tier_column)?;
    Ok((write_guard, conn))
}

fn open_local_access_logs_db_for_write(
) -> Result<(std::sync::MutexGuard<'static, ()>, Connection), String> {
    open_local_access_logs_db_with_schema_for_write(true)
}

fn serialize_token_breakdown_for_db(breakdown: Option<&CodexTokenBreakdown>) -> String {
    breakdown
        .and_then(|value| serde_json::to_string(value).ok())
        .unwrap_or_default()
}

fn deserialize_token_breakdown_from_db(raw: &str) -> Option<CodexTokenBreakdown> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    serde_json::from_str(raw).ok()
}

fn request_logs_proxy_route_select(conn: &Connection) -> Result<String, String> {
    let projection = ["proxy_route_json", "authorization_route"].into_iter().map(|column| {
        request_logs_has_column(conn, column).map(|exists| if exists { column.to_string() } else { format!("'' AS {column}") })
    }).collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
    Ok(projection.join(", "))
}

fn request_logs_authorization_fallback_select(conn: &Connection) -> Result<String, String> {
    if !diagnostics_table_exists(conn).map_err(|error| error.to_string())? {
        return Ok("'' AS authorization_attempts_json".into());
    }
    // Primary-key lookup per visible row only. Never read payloads, wait for an in-flight
    // diagnostic, or scan all diagnostics merely to decorate a paginated list.
    Ok("(SELECT CASE WHEN length(CAST(attempts_json AS BLOB)) <= 65536 THEN attempts_json ELSE '[]' END FROM request_diagnostics WHERE request_id=request_logs.request_id) AS authorization_attempts_json".into())
}

fn authorization_fallback_from_attempts_json(raw: &str) -> Option<crate::models::codex_local_access::CodexLocalAccessAuthorizationFallbackTrace> {
    if raw.is_empty() || raw.len() > 65536 { return None; }
    let attempts: Vec<CodexLocalAccessRequestAttempt> = serde_json::from_str(raw).ok()?;
    attempts.into_iter().take(REQUEST_DIAGNOSTICS_MAX_ATTEMPTS).find_map(|mut attempt| {
        normalize_authorization_fallback_trace(&mut attempt);
        attempt.authorization_fallback
    })
}

fn service_tier_adaptation_from_attempts_json(raw: &str) -> Option<crate::models::codex_local_access::CodexLocalAccessServiceTierAdaptation> {
    crate::modules::codex_request_summary::service_tier_adaptation(raw)
}

fn official_stats_account_id(local_account_id: &str) -> Option<String> {
    let local_account_id = local_account_id.trim();
    if local_account_id.is_empty() {
        return None;
    }
    codex_account::load_account(local_account_id).and_then(|account| {
        account
            .account_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

fn insert_local_access_usage_event(
    conn: &Connection,
    event: &CodexLocalAccessUsageEvent,
) -> Result<(), String> {
    let official=official_stats_account_id(&event.account_id);
    insert_local_access_usage_event_with_identity(conn,event,official.as_deref())
}

fn insert_local_access_usage_event_with_identity(conn:&Connection,event:&CodexLocalAccessUsageEvent,
    official_account_id:Option<&str>)->Result<(),String> {
    // Classify the incoming row once; readers never rewrite failed history.
    let normalized_error_category = normalized_request_log_error_category(
        event.success,
        event.error_category.trim(),
        event.error_message.trim(),
    );
    let has_service_tier_column = request_logs_has_service_tier_column(conn)
        .map_err(|e| format!("检查 API 服务日志 service_tier 列失败: {}", e))?;
    let has_reasoning_effort_column = request_logs_has_column(conn, "reasoning_effort")
        .map_err(|e| format!("检查 API 服务日志 reasoning_effort 列失败: {}", e))?;
    let service_tier = event
        .service_tier
        .as_deref()
        .and_then(normalize_proxy_service_tier)
        .unwrap_or_default();
    let reasoning_effort = event
        .reasoning_effort
        .as_deref()
        .and_then(normalize_recorded_reasoning_effort)
        .unwrap_or_default();
    // 风控检测已移除：列结构保留以兼容历史库，但不再写入新的 state 观测值。
    let turn_state_length: Option<i64> = None;
    let turn_state_class = "";
    let token_breakdown_json = serialize_token_breakdown_for_db(event.token_breakdown.as_ref());
    // Only writes add the optional snapshot column; historical rows remain unrecorded.
    ensure_request_logs_column(
        conn,
        "proxy_route_json",
        "proxy_route_json TEXT NOT NULL DEFAULT ''",
    )
    .map_err(|e| format!("添加 API 服务日志代理快照列失败: {}", e))?;
    for column in ["requested_service_tier", "response_service_tier"] {
        ensure_request_logs_column(conn, column, &format!("{column} TEXT NOT NULL DEFAULT ''"))
            .map_err(|error| format!("添加 API 服务日志 {column} 列失败: {error}"))?;
    }
    let requested_service_tier = recorded_service_tier_value(event.requested_service_tier.as_deref())
        .unwrap_or_default();
    let response_service_tier = recorded_service_tier_value(event.response_service_tier.as_deref())
        .unwrap_or_default();
    let proxy_route_json = event
        .proxy_route
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|e| format!("序列化 API 服务日志代理快照失败: {}", e))?
        .unwrap_or_default();
    if has_service_tier_column && has_reasoning_effort_column {
        conn.execute(
            r#"
            INSERT OR IGNORE INTO request_logs (
                event_key,
                timestamp,
                request_id,
                account_id,
                email,
                api_key_id,
                api_key_label,
                client_instance_id,
                model_id,
                requested_model,
                upstream_model,
                gateway_mode,
                request_kind,
                service_tier,
                reasoning_effort,
                success,
                http_status,
                error_category,
                error_message,
                latency_ms,
                input_tokens,
                output_tokens,
                total_tokens,
                cached_tokens,
                reasoning_tokens,
                token_breakdown_json,
                estimated_cost_usd,
                model_pricing_version,
                input_usd_per_million,
                output_usd_per_million,
                cached_input_usd_per_million,
                turn_state_length,
                turn_state_class,
                proxy_route_json,
                requested_service_tier,
                response_service_tier
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36)
            "#,
            params![
                local_access_log_event_key(event),
                event.timestamp,
                event.request_id.trim(),
                event.account_id.trim(),
                event.email.trim(),
                event.api_key_id.trim(),
                event.api_key_label.trim(),
                event.client_instance_id.trim(),
                event.model_id.trim(),
                event.requested_model.trim(),
                event.upstream_model.trim(),
                event
                    .gateway_mode
                    .map(gateway_mode_to_db_value)
                    .unwrap_or_default(),
                request_kind_to_db_value(event.request_kind),
                service_tier,
                reasoning_effort,
                bool_to_db_value(event.success),
                event.http_status.map(|value| value as i64),
                normalized_error_category.as_ref(),
                event.error_message.trim(),
                event.latency_ms as i64,
                event.input_tokens as i64,
                event.output_tokens as i64,
                event.total_tokens as i64,
                event.cached_tokens as i64,
                event.reasoning_tokens as i64,
                token_breakdown_json,
                event.estimated_cost_usd,
                event.model_pricing_version as i64,
                event.input_usd_per_million,
                event.output_usd_per_million,
                event.cached_input_usd_per_million,
                turn_state_length,
                turn_state_class,
                proxy_route_json,
                requested_service_tier,
                response_service_tier,
            ],
        )
        .map_err(|e| format!("写入 API 服务请求日志失败: {}", e))?;
    } else if has_service_tier_column {
        conn.execute(
            r#"
            INSERT OR IGNORE INTO request_logs (
                event_key,
                timestamp,
                request_id,
                account_id,
                email,
                api_key_id,
                api_key_label,
                client_instance_id,
                model_id,
                requested_model,
                upstream_model,
                gateway_mode,
                request_kind,
                service_tier,
                success,
                http_status,
                error_category,
                error_message,
                latency_ms,
                input_tokens,
                output_tokens,
                total_tokens,
                cached_tokens,
                reasoning_tokens,
                token_breakdown_json,
                estimated_cost_usd,
                model_pricing_version,
                input_usd_per_million,
                output_usd_per_million,
                cached_input_usd_per_million,
                turn_state_length,
                turn_state_class,
                proxy_route_json,
                requested_service_tier,
                response_service_tier
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35)
            "#,
            params![
                local_access_log_event_key(event),
                event.timestamp,
                event.request_id.trim(),
                event.account_id.trim(),
                event.email.trim(),
                event.api_key_id.trim(),
                event.api_key_label.trim(),
                event.client_instance_id.trim(),
                event.model_id.trim(),
                event.requested_model.trim(),
                event.upstream_model.trim(),
                event
                    .gateway_mode
                    .map(gateway_mode_to_db_value)
                    .unwrap_or_default(),
                request_kind_to_db_value(event.request_kind),
                service_tier,
                bool_to_db_value(event.success),
                event.http_status.map(|value| value as i64),
                normalized_error_category.as_ref(),
                event.error_message.trim(),
                event.latency_ms as i64,
                event.input_tokens as i64,
                event.output_tokens as i64,
                event.total_tokens as i64,
                event.cached_tokens as i64,
                event.reasoning_tokens as i64,
                token_breakdown_json,
                event.estimated_cost_usd,
                event.model_pricing_version as i64,
                event.input_usd_per_million,
                event.output_usd_per_million,
                event.cached_input_usd_per_million,
                turn_state_length,
                turn_state_class,
                proxy_route_json,
                requested_service_tier,
                response_service_tier,
            ],
        )
        .map_err(|e| format!("写入 API 服务请求日志失败: {}", e))?;
    } else {
        conn.execute(
            r#"
            INSERT OR IGNORE INTO request_logs (
                event_key,
                timestamp,
                request_id,
                account_id,
                email,
                api_key_id,
                api_key_label,
                client_instance_id,
                model_id,
                requested_model,
                upstream_model,
                gateway_mode,
                request_kind,
                success,
                http_status,
                error_category,
                error_message,
                latency_ms,
                input_tokens,
                output_tokens,
                total_tokens,
                cached_tokens,
                reasoning_tokens,
                token_breakdown_json,
                estimated_cost_usd,
                model_pricing_version,
                input_usd_per_million,
                output_usd_per_million,
                cached_input_usd_per_million,
                turn_state_length,
                turn_state_class,
                proxy_route_json,
                requested_service_tier,
                response_service_tier
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34)
            "#,
            params![
                local_access_log_event_key(event),
                event.timestamp,
                event.request_id.trim(),
                event.account_id.trim(),
                event.email.trim(),
                event.api_key_id.trim(),
                event.api_key_label.trim(),
                event.client_instance_id.trim(),
                event.model_id.trim(),
                event.requested_model.trim(),
                event.upstream_model.trim(),
                event
                    .gateway_mode
                    .map(gateway_mode_to_db_value)
                    .unwrap_or_default(),
                request_kind_to_db_value(event.request_kind),
                bool_to_db_value(event.success),
                event.http_status.map(|value| value as i64),
                normalized_error_category.as_ref(),
                event.error_message.trim(),
                event.latency_ms as i64,
                event.input_tokens as i64,
                event.output_tokens as i64,
                event.total_tokens as i64,
                event.cached_tokens as i64,
                event.reasoning_tokens as i64,
                token_breakdown_json,
                event.estimated_cost_usd,
                event.model_pricing_version as i64,
                event.input_usd_per_million,
                event.output_usd_per_million,
                event.cached_input_usd_per_million,
                turn_state_length,
                turn_state_class,
                proxy_route_json,
                requested_service_tier,
                response_service_tier,
            ],
        )
        .map_err(|e| format!("写入 API 服务请求日志失败: {}", e))?;
    }
    ensure_request_logs_column(conn, "authorization_route", "authorization_route TEXT NOT NULL DEFAULT ''").map_err(|error| error.to_string())?;
    if let Some(route) = event.authorization_route.as_deref().filter(|route| matches!(*route, "official" | "local_gateway")) {
        conn.execute("UPDATE request_logs SET authorization_route=?1 WHERE event_key=?2 AND authorization_route=''", params![route, local_access_log_event_key(event)]).map_err(|error| error.to_string())?;
    }
    if let Some(official_account_id) = official_account_id {
        conn.execute(
            "UPDATE request_logs SET official_account_id = ?1 WHERE event_key = ?2",
            params![official_account_id, local_access_log_event_key(event)],
        )
        .map_err(|e| format!("写入 API 服务请求日志官方账号 ID 失败: {}", e))?;
    }
    ensure_request_logs_column(conn, "output_generation_ms", "output_generation_ms INTEGER")
        .map_err(|error| format!("添加输出计时列失败: {error}"))?;
    let output_generation = event.output_generation_ms.map(|value| value.min(i64::MAX as u64) as i64);
    let event_key = local_access_log_event_key(event);
    if let Some(characters) = event.input_text_characters {
        conn.execute(
            "UPDATE request_logs SET output_generation_ms=COALESCE(?1,output_generation_ms),
                input_text_characters=?2 WHERE event_key=?3",
            params![output_generation, characters.min(i64::MAX as u64) as i64, event_key],
        ).map_err(|error| format!("保存请求字符数与输出计时失败: {error}"))?;
    } else {
        conn.execute(
            "UPDATE request_logs SET output_generation_ms=COALESCE(?1,output_generation_ms) WHERE event_key=?2",
            params![output_generation, event_key],
        ).map_err(|error| format!("保存输出计时失败: {error}"))?;
    }
    ensure_request_logs_column(conn, "first_response_ms", "first_response_ms INTEGER")
        .map_err(|error| format!("添加请求首响列失败: {error}"))?;
    let first_response_ms = event
        .first_response_ms
        .map(|value| value.min(i64::MAX as u64) as i64);
    if diagnostics_table_exists(conn).unwrap_or(false) {
        conn.execute("UPDATE request_logs SET first_response_ms=COALESCE(
            (SELECT first_response_ms FROM request_diagnostics WHERE request_id=?1),?2,first_response_ms)
            WHERE event_key=?3", params![event.request_id,first_response_ms,local_access_log_event_key(event)])
            .map_err(|error| format!("合并请求首响失败: {error}"))?;
    } else if first_response_ms.is_some() {
        conn.execute(
            "UPDATE request_logs SET first_response_ms=?1 WHERE event_key=?2",
            params![first_response_ms, local_access_log_event_key(event)],
        )
        .map_err(|error| format!("保存请求首响失败: {error}"))?;
    }
    Ok(())
}

fn persist_local_access_usage_event(event: &CodexLocalAccessUsageEvent) -> Result<(), String> {
    let (_write_guard, conn) = open_local_access_logs_db_for_write()?;
    insert_live_local_access_usage_event(&conn, event)
}

// Live Rust and sidecar events use this wrapper. Historical JSON migration
// intentionally calls the original insert function and never backfills summaries.
fn insert_live_local_access_usage_event(
    conn: &Connection,
    event: &CodexLocalAccessUsageEvent,
) -> Result<(), String> {
    ensure_remote_analytics_schema(conn).map_err(|error| error.to_string())?;
    // Failure of a settlement update rolls back its raw row and aggregates.
    // The batch writer calls the inner function inside its own transaction.
    let official=official_stats_account_id(&event.account_id);
    conn.execute_batch("SAVEPOINT cockpit_live_usage").map_err(|error|error.to_string())?;
    let result=insert_live_usage_event_in_transaction(conn,event,official.as_deref());
    if let Err(error)=result {
        conn.execute_batch("ROLLBACK TO cockpit_live_usage; RELEASE cockpit_live_usage").map_err(|rollback|format!("{error}; rollback: {rollback}"))?;
        return Err(error);
    }
    conn.execute_batch("RELEASE cockpit_live_usage").map_err(|error|error.to_string())?;
    REMOTE_ANALYTICS_REVISION.fetch_add(1,Ordering::AcqRel);
    Ok(())
}

fn insert_live_usage_event_in_transaction(conn:&Connection,event:&CodexLocalAccessUsageEvent,official:Option<&str>)->Result<(),String> {
    if event.local_rejection {
        insert_request_rejection(conn, event).map_err(|error| error.to_string())?;
        if let Some(detail) = event.rejection_diagnostics.as_ref() {
            let mut detail = normalize_rejection_diagnostics((**detail).clone());
            // The queued audit owns identity and time; a companion cannot attach elsewhere.
            detail.request_id = event.request_id.clone();
            detail.captured_at_ms = event.timestamp;
            insert_request_diagnostic(conn, detail)?;
        }
        return Ok(());
    }
    insert_local_access_usage_event_with_identity(conn, event,official)?;
    insert_request_connection_source(conn, event).map_err(|error| error.to_string())?;
    if let Some(settlement) = &event.budget_settlement {
        conn.execute("UPDATE request_logs SET settled_microusd=?1, settlement_status=?2, settled_at=?3
            WHERE event_key=?4 AND settlement_status='unrecorded'",
            params![settlement.amount_microusd.min(i64::MAX as u64) as i64,
                if settlement.metered { "settled" } else { "unmetered" },
                settlement.settled_at, local_access_log_event_key(event)])
            .map_err(|error| error.to_string())?;
    }
    refresh_live_request_summary(conn, &event.request_id);
    Ok(())
}

fn refresh_live_request_summary(conn: &Connection, request_id: &str) {
    if let Err(error) = crate::modules::codex_request_summary::refresh_request(conn, request_id) {
        logger::log_codex_api_warn(&format!(
            "请求展示摘要更新失败，原始请求日志已保留，后续请求更新可重试: {error}"
        ));
    }
}

fn migrate_local_access_json_events(
    events: &[CodexLocalAccessUsageEvent],
    include_service_tier_column: bool,
) -> Result<(), String> {
    if events.is_empty() {
        return Ok(());
    }
    let (_write_guard, mut conn) =
        open_local_access_logs_db_with_schema_for_write(include_service_tier_column)?;
    let tx = conn
        .transaction()
        .map_err(|e| format!("开始迁移 API 服务请求日志失败: {}", e))?;
    for event in events {
        insert_local_access_usage_event(&tx, event)?;
    }
    tx.commit()
        .map_err(|e| format!("提交 API 服务请求日志迁移失败: {}", e))?;
    Ok(())
}

fn count_request_logs_for_model_ids(
    conn: &Connection,
    model_ids: Option<&[String]>,
    target_pricing_version: Option<u64>,
) -> Result<u64, String> {
    if matches!(model_ids, Some(items) if items.is_empty()) {
        return Ok(0);
    }
    let model_filter = model_ids.filter(|items| !items.is_empty());
    let mut params = Vec::<SqlValue>::new();
    let mut count_sql = if let Some(model_ids) = model_filter {
        let placeholders = std::iter::repeat("?")
            .take(model_ids.len())
            .collect::<Vec<_>>()
            .join(", ");
        params.extend(
            model_ids
                .iter()
                .map(|item| SqlValue::Text(item.to_string())),
        );
        format!("SELECT COUNT(*) FROM request_logs WHERE model_id IN ({placeholders})")
    } else {
        "SELECT COUNT(*) FROM request_logs".to_string()
    };
    if let Some(target_pricing_version) = target_pricing_version {
        count_sql.push_str(if model_filter.is_some() {
            " AND model_pricing_version != ?"
        } else {
            " WHERE model_pricing_version != ?"
        });
        params.push(SqlValue::Integer(
            target_pricing_version.min(i64::MAX as u64) as i64,
        ));
    }
    let total: i64 = conn
        .query_row(count_sql.as_str(), params_from_iter(params), |row| {
            row.get(0)
        })
        .map_err(|e| format!("统计 API 服务历史估算价值重算行数失败: {}", e))?;
    Ok(total.max(0) as u64)
}

fn request_log_reprice_model_cursors(
    conn: &Connection,
    model_ids: Option<&[String]>,
) -> Result<HashMap<String, i64>, String> {
    if let Some(model_ids) = model_ids {
        return Ok(model_ids
            .iter()
            .map(|model_id| model_id.trim())
            .filter(|model_id| !model_id.is_empty())
            .map(|model_id| (model_id.to_string(), 0_i64))
            .collect());
    }

    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT model_id FROM request_logs WHERE model_id != '' ORDER BY model_id",
        )
        .map_err(|e| format!("准备 API 服务历史估算价值模型游标失败: {}", e))?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| format!("读取 API 服务历史估算价值模型游标失败: {}", e))?;
    let model_ids = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("解析 API 服务历史估算价值模型游标失败: {}", e))?;
    Ok(model_ids
        .into_iter()
        .map(|model_id| (model_id, 0_i64))
        .collect())
}

fn read_request_log_reprice_rows_for_model(
    conn: &Connection,
    model_id: &str,
    after_id: i64,
    limit: i64,
    service_tier_select: &str,
    target_pricing_version: Option<u64>,
) -> Result<Vec<RequestLogRepriceRow>, String> {
    let select_sql = format!(
        r#"
        SELECT
            id,
            event_key,
            timestamp,
            account_id,
            api_key_id,
            model_id,
            input_tokens,
            output_tokens,
            total_tokens,
            cached_tokens,
            reasoning_tokens,
            CASE WHEN length(CAST(token_breakdown_json AS BLOB))<=16384 THEN token_breakdown_json ELSE '' END AS token_breakdown_json,
            estimated_cost_usd,
            model_pricing_version,
            input_usd_per_million,
            output_usd_per_million,
            cached_input_usd_per_million,
            {service_tier_select}
        FROM request_logs
        WHERE model_id = ?1
          AND id > ?2
          AND (?4 IS NULL OR model_pricing_version != ?4)
        ORDER BY id ASC
        LIMIT ?3
        "#
    );
    let mut stmt = conn
        .prepare(select_sql.as_str())
        .map_err(|e| format!("准备 API 服务历史估算价值按模型读取失败: {}", e))?;
    let rows = stmt
        .query_map(
            params![
                model_id,
                after_id,
                limit.max(1),
                target_pricing_version.map(|version| version.min(i64::MAX as u64) as i64),
            ],
            |row| {
                let read_u64 = |name: &str| -> rusqlite::Result<u64> {
                    let value: i64 = row.get(name)?;
                    Ok(value.max(0) as u64)
                };
                let token_breakdown_json: String = row.get("token_breakdown_json")?;
                Ok(RequestLogRepriceRow {
                    id: row.get("id")?,
                    event_key: row.get("event_key")?,
                    timestamp: row.get("timestamp")?,
                    account_id: row.get("account_id")?,
                    api_key_id: row.get("api_key_id")?,
                    model_id: row.get("model_id")?,
                    usage: UsageCapture {
                        input_tokens: read_u64("input_tokens")?,
                        output_tokens: read_u64("output_tokens")?,
                        total_tokens: read_u64("total_tokens")?,
                        cached_tokens: read_u64("cached_tokens")?,
                        reasoning_tokens: read_u64("reasoning_tokens")?,
                        token_breakdown: deserialize_token_breakdown_from_db(&token_breakdown_json),
                    },
                    previous_cost_usd: row.get("estimated_cost_usd")?,
                    previous_model_pricing_version: read_u64("model_pricing_version")?,
                    previous_input_usd_per_million: row.get("input_usd_per_million")?,
                    previous_output_usd_per_million: row.get("output_usd_per_million")?,
                    previous_cached_input_usd_per_million: row
                        .get("cached_input_usd_per_million")?,
                    service_tier: row.get("service_tier")?,
                })
            },
        )
        .map_err(|e| format!("读取 API 服务历史估算价值按模型数据失败: {}", e))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("解析 API 服务历史估算价值按模型数据失败: {}", e))
}

fn read_request_log_reprice_batch(
    conn: &Connection,
    model_cursors: &mut HashMap<String, i64>,
    limit: i64,
    target_pricing_version: Option<u64>,
) -> Result<Vec<RequestLogRepriceRow>, String> {
    if model_cursors.is_empty() {
        return Ok(Vec::new());
    }
    let has_service_tier_column = request_logs_has_service_tier_column(conn)
        .map_err(|e| format!("检查 API 服务日志 service_tier 列失败: {}", e))?;
    let service_tier_select = if has_service_tier_column {
        "service_tier"
    } else {
        "'' AS service_tier"
    };
    let mut model_ids = model_cursors.keys().cloned().collect::<Vec<_>>();
    model_ids.sort_unstable();
    let mut rows = Vec::new();
    let limit = limit.max(1) as usize;

    for model_id in model_ids {
        let remaining = limit.saturating_sub(rows.len());
        if remaining == 0 {
            break;
        }
        let after_id = model_cursors.get(&model_id).copied().unwrap_or_default();
        let model_rows = read_request_log_reprice_rows_for_model(
            conn,
            model_id.as_str(),
            after_id,
            remaining as i64,
            service_tier_select,
            target_pricing_version,
        )?;
        if let Some(last) = model_rows.last() {
            if model_rows.len() < remaining {
                model_cursors.remove(&model_id);
            } else {
                model_cursors.insert(model_id.clone(), last.id);
            }
        } else {
            model_cursors.remove(&model_id);
        }
        rows.extend(model_rows);
    }
    Ok(rows)
}

fn compute_request_log_reprice_row(
    collection: Option<&CodexLocalAccessCollection>,
    row: &RequestLogRepriceRow,
) -> Option<RequestLogRepriceUpdate> {
    let pricing = resolve_effective_model_pricing_at(
        collection,
        Some(row.model_id.as_str()),
        Some(&row.usage),
        Some(row.service_tier.as_str()),
        row.timestamp,
    );
    let pricing = pricing.as_ref()?;
    let estimated_cost_usd = calculate_usage_cost_usd(Some(&row.usage), Some(pricing));
    let model_pricing_version = collection
        .map(|collection| collection.model_pricing_version)
        .unwrap_or(DEFAULT_MODEL_PRICING_VERSION)
        .max(DEFAULT_MODEL_PRICING_VERSION);
    let pricing_snapshot_unchanged = row.previous_model_pricing_version == model_pricing_version
        && row.previous_input_usd_per_million == pricing.input_usd_per_million
        && row.previous_output_usd_per_million == pricing.output_usd_per_million
        && row.previous_cached_input_usd_per_million == pricing.cached_input_usd_per_million;
    if row.previous_cost_usd.is_finite()
        && row.previous_cost_usd == estimated_cost_usd
        && pricing_snapshot_unchanged
    {
        return None;
    }
    let previous_cost_for_delta = if row.previous_cost_usd.is_finite() {
        row.previous_cost_usd
    } else {
        0.0
    };
    let estimated_cost_delta_usd = estimated_cost_usd - previous_cost_for_delta;
    let change = if estimated_cost_delta_usd.is_finite() && estimated_cost_delta_usd != 0.0 {
        Some(RequestLogRepriceChange {
            event_key: row.event_key.clone(),
            timestamp: row.timestamp,
            account_id: row.account_id.clone(),
            api_key_id: row.api_key_id.clone(),
            model_id: row.model_id.clone(),
            estimated_cost_delta_usd,
        })
    } else {
        None
    };
    Some(RequestLogRepriceUpdate {
        id: row.id,
        estimated_cost_usd,
        model_pricing_version,
        input_usd_per_million: pricing.input_usd_per_million,
        output_usd_per_million: pricing.output_usd_per_million,
        cached_input_usd_per_million: pricing.cached_input_usd_per_million,
        change,
    })
}

fn compute_request_log_reprice_updates(
    rows: Vec<RequestLogRepriceRow>,
    collection: Option<&CodexLocalAccessCollection>,
) -> Vec<RequestLogRepriceUpdate> {
    if rows.len() < MODEL_PRICING_REPRICE_PARALLEL_MIN_ROWS {
        return rows
            .iter()
            .filter_map(|row| compute_request_log_reprice_row(collection, row))
            .collect();
    }

    let thread_count = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1)
        .min(rows.len());
    if thread_count <= 1 {
        return rows
            .iter()
            .filter_map(|row| compute_request_log_reprice_row(collection, row))
            .collect();
    }

    let chunk_size = (rows.len() + thread_count - 1) / thread_count;
    let chunks = rows.chunks(chunk_size).collect::<Vec<_>>();
    std::thread::scope(|scope| {
        let handles = chunks
            .into_iter()
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .filter_map(|row| compute_request_log_reprice_row(collection, row))
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .flat_map(|handle| {
                handle
                    .join()
                    .expect("model pricing reprice worker panicked")
            })
            .collect()
    })
}

fn write_request_log_reprice_updates(
    conn: &mut Connection,
    updates: &[RequestLogRepriceUpdate],
) -> Result<Vec<RequestLogRepriceChange>, String> {
    if updates.is_empty() {
        return Ok(Vec::new());
    }
    let tx = conn
        .transaction()
        .map_err(|e| format!("开始 API 服务历史估算价值批量写回失败: {}", e))?;
    {
        let mut update_stmt = tx
            .prepare(
                r#"
                UPDATE request_logs
                SET
                    estimated_cost_usd = ?2,
                    model_pricing_version = ?3,
                    input_usd_per_million = ?4,
                    output_usd_per_million = ?5,
                    cached_input_usd_per_million = ?6
                WHERE id = ?1
                "#,
            )
            .map_err(|e| format!("准备 API 服务历史估算价值批量写回失败: {}", e))?;
        for update in updates {
            update_stmt
                .execute(params![
                    update.id,
                    update.estimated_cost_usd,
                    update.model_pricing_version as i64,
                    update.input_usd_per_million,
                    update.output_usd_per_million,
                    update.cached_input_usd_per_million,
                ])
                .map_err(|e| {
                    format!(
                        "写回 API 服务历史估算价值失败: id={}, error={}",
                        update.id, e
                    )
                })?;
        }
    }
    tx.commit()
        .map_err(|e| format!("提交 API 服务历史估算价值批量写回失败: {}", e))?;
    REMOTE_ANALYTICS_REVISION.fetch_add(1,Ordering::AcqRel);

    Ok(updates
        .iter()
        .filter_map(|update| update.change.clone())
        .collect())
}

fn emit_model_pricing_reprice_event(
    app: &AppHandle,
    job_id: u64,
    phase: &str,
    total: u64,
    processed: u64,
    updated: u64,
    model_ids: &[String],
    message: &str,
) {
    let _ = app.emit(
        CODEX_LOCAL_ACCESS_MODEL_PRICING_REPRICE_EVENT,
        json!({
            "jobId": job_id,
            "phase": phase,
            "total": total,
            "processed": processed,
            "updated": updated,
            "modelIds": model_ids,
            "message": message,
        }),
    );
}

async fn model_pricing_reprice_has_newer_pending_job(job_id: u64) -> bool {
    let worker = model_pricing_reprice_worker().lock().await;
    worker
        .pending
        .as_ref()
        .map(|pending| pending.job_id > job_id)
        .unwrap_or(false)
}

async fn apply_reprice_changes_to_runtime_stats(changes: &[RequestLogRepriceChange]) {
    if changes.is_empty() {
        return;
    }
    {
        let mut runtime = gateway_runtime().lock().await;
        apply_reprice_changes_to_stats(&mut runtime.stats, changes);
        runtime.stats_dirty = true;
        runtime.stats_revision = runtime.stats_revision.wrapping_add(1);
    }
    schedule_stats_flush_if_needed().await;
}

async fn queue_model_pricing_reprice(
    app: AppHandle,
    collection: CodexLocalAccessCollection,
    model_ids: Vec<String>,
) {
    let model_ids = normalize_reprice_model_ids(model_ids);
    if model_ids.is_empty() {
        return;
    }

    let should_spawn = {
        let mut worker = model_pricing_reprice_worker().lock().await;
        worker.next_job_id = worker.next_job_id.saturating_add(1);
        let job_id = worker.next_job_id;
        let mut pending_model_ids = model_ids;
        if worker.running {
            pending_model_ids.extend(worker.active_model_ids.iter().cloned());
            if let Some(pending) = worker.pending.as_ref() {
                pending_model_ids.extend(pending.model_ids.iter().cloned());
            }
        }
        worker.pending = Some(ModelPricingRepriceJob {
            job_id,
            collection,
            model_ids: normalize_reprice_model_ids(pending_model_ids),
        });
        if worker.running {
            false
        } else {
            worker.running = true;
            true
        }
    };

    if should_spawn {
        tokio::spawn(async move {
            run_model_pricing_reprice_worker(app).await;
        });
    }
}

async fn run_model_pricing_reprice_in_background(
    work: impl FnOnce() + Send + 'static,
) -> Result<(), String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| format!("历史价格重算任务失败: {error}"))
}

#[cfg(test)]
mod model_pricing_background_tests {
    #[tokio::test(flavor = "current_thread")]
    async fn slow_reprice_work_does_not_block_async_runtime_progress() {
        let started = std::time::Instant::now();
        let work = tokio::spawn(super::run_model_pricing_reprice_in_background(|| {
            std::thread::sleep(std::time::Duration::from_millis(300));
        }));
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert!(started.elapsed() < std::time::Duration::from_millis(200));
        assert!(
            !work.is_finished(),
            "async work must progress before the slow batch ends"
        );
        work.await.unwrap().unwrap();
    }
}

async fn run_model_pricing_reprice_worker(app: AppHandle) {
    loop {
        let job = {
            let mut worker = model_pricing_reprice_worker().lock().await;
            let Some(job) = worker.pending.take() else {
                worker.running = false;
                worker.active_model_ids.clear();
                return;
            };
            worker.active_model_ids = job.model_ids.clone();
            job
        };

        let job_id = job.job_id;
        let model_ids = job.model_ids.clone();
        let job_app = app.clone();
        // SQLite waits and price calculations stay off the async runtime threads.
        if let Err(error) = run_model_pricing_reprice_in_background(move || {
            tauri::async_runtime::block_on(run_model_pricing_reprice_job(job_app, job));
        })
        .await
        {
            logger::log_codex_api_warn(&error);
            emit_model_pricing_reprice_event(&app, job_id, "failed", 0, 0, 0, &model_ids, &error);
        }

        let mut worker = model_pricing_reprice_worker().lock().await;
        if worker.pending.is_none() {
            worker.active_model_ids.clear();
        }
    }
}

fn try_background_reprice_batch(conn:&mut Connection,cursors:&mut HashMap<String,i64>,
    collection:&CodexLocalAccessCollection,version:u64)->Result<Option<(u64,u64,Vec<RequestLogRepriceChange>)>,String> {
    let Some(_resource)=crate::modules::background_maintenance::try_resource() else {return Ok(None);};
    let Ok(_writer)=local_access_logs_db_write_lock().try_lock() else {return Ok(None);};
    // Commit the cursor only after the transaction commits; a SQL interruption
    // or writer failure leaves this batch retryable.
    let mut next=cursors.clone();
    let rows=with_request_log_sql_budget(conn,crate::modules::background_maintenance::BATCH_TIME,||
        read_request_log_reprice_batch(conn,&mut next,crate::modules::background_maintenance::BATCH_ROWS as i64,Some(version)))?;
    let count=rows.len() as u64;
    let updates=compute_request_log_reprice_updates(rows,Some(collection));
    let updated=updates.len() as u64;
    let changes=write_request_log_reprice_updates(conn,&updates)?;
    *cursors=next;
    Ok(Some((count,updated,changes)))
}

async fn run_model_pricing_reprice_job(app: AppHandle, job: ModelPricingRepriceJob) {
    let mut conn = match open_local_access_logs_db() {
        Ok(conn) => conn,
        Err(error) => {
            logger::log_codex_api_warn(&format!(
                "打开 API 服务日志数据库以后台重算历史估算价值失败: {}",
                error
            ));
            emit_model_pricing_reprice_event(
                &app,
                job.job_id,
                "failed",
                0,
                0,
                0,
                &job.model_ids,
                &error,
            );
            return;
        }
    };
    let target_pricing_version = job.collection.model_pricing_version;
    let total = match count_request_logs_for_model_ids(
        &conn,
        Some(&job.model_ids),
        Some(target_pricing_version),
    ) {
        Ok(total) => total,
        Err(error) => {
            logger::log_codex_api_warn(&format!(
                "统计 API 服务后台历史估算价值重算行数失败: {}",
                error
            ));
            emit_model_pricing_reprice_event(
                &app,
                job.job_id,
                "failed",
                0,
                0,
                0,
                &job.model_ids,
                &error,
            );
            return;
        }
    };
    let mut model_cursors = match request_log_reprice_model_cursors(&conn, Some(&job.model_ids)) {
        Ok(cursors) => cursors,
        Err(error) => {
            logger::log_codex_api_warn(&format!(
                "准备 API 服务后台历史估算价值模型游标失败: {}",
                error
            ));
            emit_model_pricing_reprice_event(
                &app,
                job.job_id,
                "failed",
                0,
                0,
                0,
                &job.model_ids,
                &error,
            );
            return;
        }
    };

    let mut processed = 0_u64;
    let mut updated = 0_u64;
    emit_model_pricing_reprice_event(
        &app,
        job.job_id,
        "started",
        total,
        processed,
        updated,
        &job.model_ids,
        "",
    );

    loop {
        if model_pricing_reprice_has_newer_pending_job(job.job_id).await {
            emit_model_pricing_reprice_event(
                &app,
                job.job_id,
                "superseded",
                total,
                processed,
                updated,
                &job.model_ids,
                "",
            );
            return;
        }

        let (processed_rows, updated_rows, batch_changes) = match try_background_reprice_batch(
            &mut conn,&mut model_cursors,&job.collection,target_pricing_version,
        ) {
            Ok(Some(batch))=>batch,
            Ok(None)=>{tokio::time::sleep(Duration::from_millis(150)).await;continue;},
            Err(error)=>{
                logger::log_codex_api_warn(&format!("API 服务后台价格重算失败，可重试: {error}"));
                emit_model_pricing_reprice_event(&app,job.job_id,"failed",total,processed,updated,&job.model_ids,&error);
                return;
            }
        };
        processed = processed.saturating_add(processed_rows).min(total);
        updated = updated.saturating_add(updated_rows);
        // Apply each bounded batch and release it instead of retaining the entire history.
        apply_reprice_changes_to_runtime_stats(&batch_changes).await;

        if processed_rows == 0 {
            break;
        }

        emit_model_pricing_reprice_event(
            &app,
            job.job_id,
            "running",
            total,
            processed,
            updated,
            &job.model_ids,
            "",
        );

        if model_cursors.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    emit_model_pricing_reprice_event(
        &app,
        job.job_id,
        "completed",
        total,
        processed,
        updated,
        &job.model_ids,
        "",
    );
}

fn reprice_request_logs_with_model_ids(
    conn: &mut Connection,
    collection: Option<&CodexLocalAccessCollection>,
    model_ids: Option<&[String]>,
) -> Result<Vec<RequestLogRepriceChange>, String> {
    if matches!(model_ids, Some(items) if items.is_empty()) {
        return Ok(Vec::new());
    }
    let has_service_tier_column = request_logs_has_service_tier_column(conn)
        .map_err(|e| format!("检查 API 服务日志 service_tier 列失败: {}", e))?;
    let mut model_cursors = request_log_reprice_model_cursors(conn, model_ids)?;
    let mut changes = Vec::new();
    while !model_cursors.is_empty() {
        let rows = read_request_log_reprice_batch(
            conn,
            &mut model_cursors,
            MODEL_PRICING_REPRICE_BATCH_SIZE,
            None,
        )?;
        if rows.is_empty() {
            break;
        }
        let updates = compute_request_log_reprice_updates(rows, collection);
        if !updates.is_empty() {
            let _write_guard = lock_local_access_logs_db_write()?;
            changes.extend(write_request_log_reprice_updates(conn, &updates)?);
        }
    }

    if !has_service_tier_column {
        let _write_guard = lock_local_access_logs_db_write()?;
        conn.execute(
            "ALTER TABLE request_logs ADD COLUMN service_tier TEXT NOT NULL DEFAULT ''",
            [],
        )
        .map_err(|e| format!("补齐 API 服务日志 service_tier 列失败: {}", e))?;
    }
    Ok(changes)
}

fn clear_local_access_usage_events_db() -> Result<(), String> {
    REQUEST_LOG_RECORDS_CLEARED_BEFORE.store(now_ms(), Ordering::SeqCst);
    REQUEST_LOG_WRITE_EPOCH.fetch_add(1, Ordering::SeqCst);
    let (_write_guard, conn) = open_local_access_logs_db_for_write()?;
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| format!("开始清空 API 服务请求日志失败: {}", e))?;
    if diagnostics_table_exists(&conn).unwrap_or(false) {
        conn.execute("DELETE FROM request_diagnostics", [])
            .map_err(|e| format!("清空 API 服务请求诊断失败: {}", e))?;
    }
    conn.execute("DELETE FROM overload_attempts_v1", []).map_err(|error| error.to_string())?;
    crate::modules::codex_request_summary::clear_if_present(&conn)?;
    conn.execute("DELETE FROM request_logs", [])
        .map_err(|e| format!("清空 API 服务请求日志失败: {}", e))?;
    conn.execute("DELETE FROM request_log_rejections", [])
        .map_err(|e| format!("清空 API 服务策略拒绝日志失败: {e}"))?;
    conn.execute_batch("COMMIT")
        .map_err(|e| format!("提交清空 API 服务请求日志失败: {}", e))?;
    let _ = conn.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);");
    REMOTE_ANALYTICS_REVISION.fetch_add(1,Ordering::AcqRel);
    Ok(())
}

fn usage_event_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CodexLocalAccessUsageEvent> {
    let request_kind: String = row.get("request_kind")?;
    let service_tier: String = row.get("service_tier")?;
    let reasoning_effort: String = row.get::<_, String>("reasoning_effort").unwrap_or_default();
    let success: i64 = row.get("success")?;
    let http_status: Option<i64> = row.get("http_status")?;
    let gateway_mode: String = row.get("gateway_mode")?;
    let token_breakdown_json: String = row.get("token_breakdown_json")?;
    let read_u64 = |name: &str| -> rusqlite::Result<u64> {
        let value: i64 = row.get(name)?;
        Ok(value.max(0) as u64)
    };
    let mut event = CodexLocalAccessUsageEvent {
        local_rejection: false,
        rejection_diagnostics: None,
        connection_source: request_connection_source_from_row(row),
        budget_settlement: None,
        service_tier_adaptation: row.get::<_, String>("authorization_route").ok()
            .filter(|route| route == "official")
            .and_then(|_| row.get::<_, Option<String>>("authorization_attempts_json").ok().flatten())
            .as_deref().and_then(service_tier_adaptation_from_attempts_json),
        authorization_route: row.get::<_, String>("authorization_route").ok().filter(|route| matches!(route.as_str(), "official" | "local_gateway")),
        authorization_fallback: row.get::<_, Option<String>>("authorization_attempts_json").ok().flatten()
            .as_deref().and_then(authorization_fallback_from_attempts_json),
        timestamp: row.get("timestamp")?,
        request_id: row.get("request_id")?,
        account_id: row.get("account_id")?,
        email: row.get("email")?,
        api_key_id: row.get("api_key_id")?,
        api_key_label: row.get("api_key_label")?,
        client_instance_id: row
            .get::<_, String>("client_instance_id")
            .unwrap_or_else(|_| String::new()),
        proxy_route: row
            .get::<_, String>("proxy_route_json")
            .ok()
            .filter(|raw| !raw.trim().is_empty())
            .and_then(|raw| serde_json::from_str(&raw).ok()),
        model_id: row.get("model_id")?,
        requested_model: row.get::<_, String>("requested_model").unwrap_or_default(),
        upstream_model: row.get::<_, String>("upstream_model").unwrap_or_default(),
        gateway_mode: gateway_mode_from_db_value(gateway_mode.as_str()),
        request_kind: request_kind_from_db_value(request_kind.as_str()),
        service_tier: normalize_proxy_service_tier(service_tier.as_str()).map(str::to_string),
        requested_service_tier: recorded_service_tier_value(
            row.get::<_, String>("requested_service_tier").ok().as_deref(),
        ),
        response_service_tier: recorded_service_tier_value(
            row.get::<_, String>("response_service_tier").ok().as_deref(),
        ),
        reasoning_effort: normalize_recorded_reasoning_effort(reasoning_effort.as_str())
            .map(str::to_string),
        success: success != 0,
        http_status: http_status.and_then(|value| u16::try_from(value).ok()),
        error_category: row.get("error_category")?,
        error_message: row.get("error_message")?,
        latency_ms: read_u64("latency_ms")?,
        first_response_ms: row
            .get::<_, Option<i64>>("first_response_ms")
            .ok()
            .flatten()
            .and_then(|value| u64::try_from(value).ok()),
        input_text_characters: row
            .get::<_, Option<i64>>("input_text_characters")
            .unwrap_or_default()
            .and_then(|value| u64::try_from(value).ok()),
        output_generation_ms: row
            .get::<_, Option<i64>>("output_generation_ms")
            .ok()
            .flatten()
            .and_then(|value| u64::try_from(value).ok()),
        input_tokens: read_u64("input_tokens")?,
        output_tokens: read_u64("output_tokens")?,
        total_tokens: read_u64("total_tokens")?,
        cached_tokens: read_u64("cached_tokens")?,
        reasoning_tokens: read_u64("reasoning_tokens")?,
        token_breakdown: deserialize_token_breakdown_from_db(&token_breakdown_json),
        estimated_cost_usd: row.get("estimated_cost_usd")?,
        model_pricing_version: read_u64("model_pricing_version")?,
        input_usd_per_million: row.get("input_usd_per_million")?,
        output_usd_per_million: row.get("output_usd_per_million")?,
        cached_input_usd_per_million: row.get("cached_input_usd_per_million")?,
    };
    // A background migration may not have reached this row yet. Decode the
    // same category on either side of its checkpoint, without another scan.
    normalize_request_log_event_category(&mut event);
    Ok(event)
}

fn for_each_local_access_usage_event_since<F>(since: i64, on_event: F) -> Result<(), String>
where
    F: FnMut(CodexLocalAccessUsageEvent) -> Result<(), String>,
{
    let conn = open_local_access_logs_db()?;
    for_each_local_access_usage_event_since_from_conn(&conn, since, on_event)
}

fn for_each_local_access_usage_event_since_from_conn<F>(
    conn: &Connection,
    since: i64,
    on_event: F,
) -> Result<(), String>
where
    F: FnMut(CodexLocalAccessUsageEvent) -> Result<(), String>,
{
    for_each_usage_event_from_conn(conn,since,None,on_event)
}

fn for_each_usage_event_from_conn<F>(conn:&Connection,since:i64,limit:Option<usize>,mut on_event:F)->Result<(),String>
where F:FnMut(CodexLocalAccessUsageEvent)->Result<(),String> {
    let service_tier_select = if request_logs_has_service_tier_column(conn)
        .map_err(|e| format!("检查 API 服务日志 service_tier 列失败: {}", e))?
    {
        "service_tier"
    } else {
        "'' AS service_tier"
    };
    let reasoning_effort_select = if request_logs_has_column(conn, "reasoning_effort")
        .map_err(|e| format!("检查 API 服务日志 reasoning_effort 列失败: {}", e))?
    {
        "reasoning_effort"
    } else {
        "'' AS reasoning_effort"
    };
    let service_tier_evidence_select = request_logs_service_tier_evidence_select(conn)?;
    let proxy_route_select = request_logs_proxy_route_select(conn)?;
    let first_response_select = request_logs_first_response_select(conn)?;
    let input_characters_select = request_logs_input_characters_select(conn)?;
    let output_generation_select = request_logs_output_generation_select(conn)?;
    let load_sql = format!(
        r#"
            SELECT
                timestamp,
                request_id,
                account_id,
                email,
                api_key_id,
                api_key_label,
                client_instance_id,
                model_id,
                requested_model,
                upstream_model,
                gateway_mode,
                request_kind,
                {service_tier_select},
                {reasoning_effort_select},
                {service_tier_evidence_select},
                {proxy_route_select},
            {first_response_select}, {output_generation_select}, {input_characters_select},
                turn_state_length,
                turn_state_class,
                success,
                http_status,
                error_category,
                error_message,
                latency_ms,
                input_tokens,
                output_tokens,
                total_tokens,
                cached_tokens,
                reasoning_tokens,
                token_breakdown_json,
                estimated_cost_usd,
                model_pricing_version,
                input_usd_per_million,
                output_usd_per_million,
                cached_input_usd_per_million
            FROM request_logs
            WHERE timestamp >= ?1
            ORDER BY timestamp ASC, id ASC
            "#
    );
    let load_sql=if let Some(limit)=limit {
        // Restrict rows before decoding payload/JSON fields, then restore the
        // chronological order expected by the bounded recent-event cache.
        format!("SELECT * FROM ({}) ORDER BY timestamp ASC,log_order_id ASC",load_sql.replacen("SELECT","SELECT id AS log_order_id,",1).replace("ORDER BY timestamp ASC, id ASC",&format!("ORDER BY timestamp DESC, id DESC LIMIT {limit}")))
    } else { load_sql };
    let mut stmt = conn
        .prepare(load_sql.as_str())
        .map_err(|e| format!("准备 API 服务日志读取失败: {}", e))?;
    let rows = stmt
        .query_map(params![since], usage_event_from_row)
        .map_err(|e| format!("读取 API 服务日志失败: {}", e))?;
    for row in rows {
        let event = row.map_err(|e| format!("解析 API 服务日志失败: {}", e))?;
        on_event(event)?;
    }
    Ok(())
}

fn local_calendar_window_starts(now: i64) -> (i64, i64, i64) {
    let starts = calendar_stats_window_starts(now);
    (starts.day, starts.week, starts.month)
}

fn stats_range_since(stats_range: Option<&str>) -> Option<i64> {
    let (day_since, week_since, month_since) = local_calendar_window_starts(now_ms());
    match stats_range.map(str::trim) {
        Some("daily") => Some(day_since),
        Some("weekly") => Some(week_since),
        Some("monthly") => Some(month_since),
        _ => None,
    }
}

fn normalize_log_filter(value: Option<String>) -> Option<String> {
    value
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
}

fn push_like_filter(
    clauses: &mut Vec<String>,
    params: &mut Vec<SqlValue>,
    clause: &str,
    value: Option<String>,
) {
    if let Some(value) = normalize_log_filter(value) {
        clauses.push(clause.to_string());
        params.push(SqlValue::Text(format!("%{}%", value)));
    }
}

fn empty_usage_event_page(page: u32, page_size: u32) -> CodexLocalAccessUsageEventPage {
    CodexLocalAccessUsageEventPage {
        events: Vec::new(),
        total: 0,
        page: page.max(1),
        page_size: page_size.clamp(1, 200),
        total_pages: 1,
    }
}

/// Only completed local API-service metadata is exposed to the account proxy UI.
/// This log does not record or prove the public exit of each request.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexAccountProxyRecentRequest {
    timestamp: i64,
    model_id: String,
    success: bool,
    http_status: Option<i64>,
    latency_ms: i64,
}

fn query_recent_account_proxy_requests_from_conn(
    conn: &Connection,
    account_id: &str,
) -> Result<Vec<CodexAccountProxyRecentRequest>, SqliteError> {
    let mut stmt = conn.prepare(
        "SELECT timestamp, model_id, success, http_status, latency_ms \
         FROM request_logs WHERE account_id = ?1 AND gateway_mode = 'sidecar' \
         ORDER BY timestamp DESC, id DESC LIMIT 8",
    )?;
    let rows = stmt.query_map(params![account_id], |row| {
        Ok(CodexAccountProxyRecentRequest {
            timestamp: row.get(0)?,
            model_id: row.get(1)?,
            success: row.get::<_, i64>(2)? != 0,
            http_status: row.get(3)?,
            latency_ms: row.get(4)?,
        })
    })?;
    rows.collect()
}

pub async fn query_recent_account_proxy_requests(
    account_id: String,
) -> Result<Vec<CodexAccountProxyRecentRequest>, String> {
    if account_id.trim().is_empty()
        || account_id.len() > 256
        || account_id.chars().any(char::is_control)
    {
        return Err("PROXY_INVALID_ACCOUNT".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let path = local_access_logs_db_path()?;
        read_recent_account_proxy_requests(&path, &account_id)
    })
    .await
    .map_err(|_| "PROXY_LOGS_UNAVAILABLE".to_string())?
}

// Historical metadata is independent of today's account/proxy/engine configuration.
// Keep this a read-only path: no account decryption, runtime startup or DB migration.
fn read_recent_account_proxy_requests(
    path: &Path,
    account_id: &str,
) -> Result<Vec<CodexAccountProxyRecentRequest>, String> {
    if !path
        .try_exists()
        .map_err(|_| "PROXY_LOGS_UNAVAILABLE".to_string())?
    {
        return Ok(Vec::new());
    }
    let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| "PROXY_LOGS_UNAVAILABLE".to_string())?;
    conn.busy_timeout(Duration::from_secs(1))
        .map_err(|_| "PROXY_LOGS_UNAVAILABLE".to_string())?;
    query_recent_account_proxy_requests_from_conn(&conn, account_id)
        .map_err(|_| "PROXY_LOGS_UNAVAILABLE".to_string())
}

#[cfg(test)]
mod account_proxy_recent_request_tests {
    use super::*;

    #[test]
    fn history_reads_need_only_the_log_db_and_never_create_or_repair_it() {
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let fixture = Fixture(
            std::env::temp_dir().join(format!("cockpit-proxy-history-{}", uuid::Uuid::new_v4())),
        );
        fs::create_dir_all(&fixture.0).unwrap();
        let path = fixture.0.join("history.db");
        // No account file, binding, unified settings, or engine exists in this fixture.
        assert!(read_recent_account_proxy_requests(&path, "unbound-account")
            .unwrap()
            .is_empty());
        assert!(
            !path.exists(),
            "reading absent history must not create a database"
        );
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE request_logs (
            id INTEGER PRIMARY KEY, timestamp INTEGER, account_id TEXT, gateway_mode TEXT,
            model_id TEXT, success INTEGER, http_status INTEGER, latency_ms INTEGER
        );",
        )
        .unwrap();
        for id in 1..=12 {
            conn.execute("INSERT INTO request_logs VALUES (?1, ?1, 'unbound-account', 'sidecar', 'model', 1, 200, 10)", params![id]).unwrap();
        }
        drop(conn);
        let before = fs::read(&path).unwrap();
        let rows = read_recent_account_proxy_requests(&path, "unbound-account").unwrap();
        assert_eq!(
            rows.iter().map(|row| row.timestamp).collect::<Vec<_>>(),
            vec![12, 11, 10, 9, 8, 7, 6, 5]
        );
        assert!(read_recent_account_proxy_requests(&path, "other-account")
            .unwrap()
            .is_empty());
        assert_eq!(
            fs::read(&path).unwrap(),
            before,
            "history reads must not modify storage"
        );
        fs::write(&path, b"corrupt sqlite database").unwrap();
        assert_eq!(
            read_recent_account_proxy_requests(&path, "unbound-account").unwrap_err(),
            "PROXY_LOGS_UNAVAILABLE"
        );
        assert_eq!(fs::read(&path).unwrap(), b"corrupt sqlite database");
    }

    #[test]
    fn recent_request_summary_filters_exact_account_and_excludes_secrets() {
        let conn = Connection::open_in_memory().expect("open database");
        conn.execute_batch(
            "CREATE TABLE request_logs (
            id INTEGER PRIMARY KEY, timestamp INTEGER, account_id TEXT, gateway_mode TEXT,
            model_id TEXT, success INTEGER, http_status INTEGER, latency_ms INTEGER,
            error_message TEXT, api_key_label TEXT
        );",
        )
        .expect("create request log table");
        for (id, account_id, gateway_mode) in [
            (1, "account-a", "sidecar"),
            (2, "account-a-other", "sidecar"),
            (3, "account-a", "legacy"),
        ] {
            conn.execute(
                "INSERT INTO request_logs (id, timestamp, account_id, gateway_mode, model_id, success, http_status, latency_ms, error_message, api_key_label)
                 VALUES (?1, ?1, ?2, ?3, 'gpt-test', 1, 200, 12, 'secret-error', 'secret-key')",
                params![id, account_id, gateway_mode],
            ).expect("insert request log");
        }
        let rows = query_recent_account_proxy_requests_from_conn(&conn, "account-a")
            .expect("query recent requests");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].timestamp, 1);
        let serialized = serde_json::to_string(&rows).expect("serialize summary");
        assert!(!serialized.contains("secret-error"));
        assert!(!serialized.contains("secret-key"));
        assert!(!serialized.contains("account-a"));
    }
}

// Thread IDs identify chats; session IDs are a fallback for clients without threads.
fn push_session_filter(
    clauses: &mut Vec<String>,
    params: &mut Vec<SqlValue>,
    session: Option<String>,
    indexed: bool,
) {
    if let Some(session) = normalize_log_filter(session) {
        if indexed {
            clauses.push("request_id IN (SELECT request_id FROM request_session_lookup WHERE effective_session_id = ? COLLATE NOCASE)".into());
        } else {
            // Only while the bounded diagnostic projection is being backfilled.
            // Start with diagnostics, never probe them once for every log row.
            clauses.push("request_id IN (SELECT request_id FROM request_diagnostics WHERE client_identity_captured=1 AND COALESCE(NULLIF(client_thread_id,''),client_session_id) = ? COLLATE NOCASE)".into());
        }
        params.push(SqlValue::Text(session));
    }
}

fn push_account_log_filter(
    clauses: &mut Vec<String>,
    params: &mut Vec<SqlValue>,
    account_query: Option<String>,
    account_name_matches: &[String],
) -> Result<(), String> {
    let Some(query) = normalize_log_filter(account_query) else {
        return Ok(());
    };
    let like = format!("%{query}%");
    params.extend([SqlValue::Text(like.clone()), SqlValue::Text(like)]);
    if account_name_matches.is_empty() {
        clauses.push("(account_id LIKE ? OR email LIKE ?)".into());
    } else {
        clauses.push(
            "(account_id LIKE ? OR email LIKE ? OR account_id IN (SELECT value FROM json_each(?)))"
                .into(),
        );
        let ids = serde_json::to_string(account_name_matches).map_err(|error| error.to_string())?;
        params.push(SqlValue::Text(ids));
    }
    Ok(())
}

fn query_local_access_usage_events_blocking(
    conn: &Connection,
    page: u32,
    page_size: u32,
    stats_range: Option<String>,
    start_at: Option<i64>,
    end_at: Option<i64>,
    model_query: Option<String>,
    account_query: Option<String>,
    account_name_matches: Option<Vec<String>>,
    account_id: Option<String>,
    api_key_id: Option<String>,
    api_key_query: Option<String>,
    instance_query: Option<String>,
    session_query: Option<String>,
    gateway_mode: Option<CodexLocalAccessGatewayMode>,
    request_kind: Option<CodexLocalAccessRequestKind>,
    success: Option<bool>,
    error_category: Option<String>,
    min_total_tokens: Option<i64>,
    account_ids: Option<Vec<String>>,
    connection_source_filter: RequestConnectionSourceFilter,
) -> Result<CodexLocalAccessUsageEventPage, String> {
    let page_size = page_size.clamp(1, 200);
    let page = page.max(1);
    let mut clauses = Vec::new();
    let mut params = Vec::<SqlValue>::new();
    for (column,value) in [("account_id",account_id),("api_key_id",api_key_id)] {
        if let Some(value)=normalize_log_filter(value) {
            clauses.push(format!("{column} = ?"));
            params.push(SqlValue::Text(value));
        }
    }

    if let Some(ids) = account_ids.filter(|ids| !ids.is_empty()) {
        clauses.push("account_id IN (SELECT value FROM json_each(?))".into());
        params.push(SqlValue::Text(serde_json::to_string(&ids).map_err(|error| error.to_string())?));
    }

    if let Some(start_at) = start_at {
        clauses.push("timestamp >= ?".to_string());
        params.push(SqlValue::Integer(start_at));
    } else if let Some(since) = stats_range_since(stats_range.as_deref()) {
        clauses.push("timestamp >= ?".to_string());
        params.push(SqlValue::Integer(since));
    }
    if let Some(end_at) = end_at {
        clauses.push("timestamp <= ?".to_string());
        params.push(SqlValue::Integer(end_at));
    }
    // 模型筛选同时匹配客户端请求模型与实际上游模型：
    // 例如用 `cpa/gpt-5.6-sol` 或 `glm-5.3` 都能命中同一条路由日志。
    push_like_filter(
        &mut clauses,
        &mut params,
        "(model_id LIKE ? OR requested_model LIKE ? OR upstream_model LIKE ?)",
        model_query.clone(),
    );
    if let Some(model_query) = normalize_log_filter(model_query) {
        params.push(SqlValue::Text(format!("%{}%", model_query)));
        params.push(SqlValue::Text(format!("%{}%", model_query)));
    }
    push_account_log_filter(
        &mut clauses,
        &mut params,
        account_query,
        account_name_matches.as_deref().unwrap_or_default(),
    )?;
    push_like_filter(
        &mut clauses,
        &mut params,
        "(api_key_id LIKE ? OR api_key_label LIKE ?)",
        api_key_query.clone(),
    );
    if let Some(api_key_query) = normalize_log_filter(api_key_query) {
        params.push(SqlValue::Text(format!("%{}%", api_key_query)));
    }
    if let Some(instance) = normalize_log_filter(instance_query) {
        clauses.push("client_instance_id = ?".into());
        params.push(SqlValue::Text(instance));
    }
    if let Some(gateway_mode) = gateway_mode {
        clauses.push("gateway_mode = ?".to_string());
        params.push(SqlValue::Text(
            gateway_mode_to_db_value(gateway_mode).to_string(),
        ));
    }
    if let Some(request_kind) = request_kind {
        clauses.push("request_kind = ?".to_string());
        params.push(SqlValue::Text(
            request_kind_to_db_value(request_kind).to_string(),
        ));
    }
    if let Some(success) = success {
        clauses.push("success = ?".to_string());
        params.push(SqlValue::Integer(bool_to_db_value(success)));
    }
    if let Some(minimum) = min_total_tokens {
        clauses.push("total_tokens >= ?".into());
        params.push(SqlValue::Integer(minimum));
    }
    push_like_filter(
        &mut clauses,
        &mut params,
        "error_category LIKE ?",
        error_category,
    );

    ensure_session_query_index(&conn).map_err(|e| e.to_string())?;
    let indexed = session_query_index_ready(&conn);
    if !indexed && diagnostics_table_exists(&conn).unwrap_or(false) { schedule_session_query_backfill(); }
    if diagnostics_table_exists(&conn).unwrap_or(false) {
        push_session_filter(&mut clauses, &mut params, session_query, indexed);
    } else if normalize_log_filter(session_query).is_some() {
        clauses.push("0".into());
    }
    connection_source_filter.append_sql(&mut clauses, &mut params);
    let where_sql = if clauses.is_empty() { String::new() } else { format!(" WHERE {}", clauses.join(" AND ")) };
    with_request_log_sql_budget(&conn, ACCOUNT_WINDOW_QUERY_BUDGET, || {
    let transaction = conn.unchecked_transaction().map_err(|error| error.to_string())?;
    let conn = &transaction;
    let audit_cte = request_logs_with_rejections_cte(conn).map_err(|error| error.to_string())?;
    let total_sql = format!("{audit_cte}SELECT COUNT(*) FROM request_logs{where_sql}");
    let total: u64 = match conn.query_row(
        total_sql.as_str(),
        params_from_iter(params.clone()),
        |row| row.get::<_, i64>(0),
    ) {
        Ok(total) => total.max(0) as u64,
        Err(error) => {
            logger::log_codex_api_warn(&format!(
                "统计 API 服务请求日志失败，本次查询未完成: {}",
                error
            ));
            return Err(error.to_string());
        }
    };
    let total_pages = ((total + page_size as u64 - 1) / page_size as u64)
        .max(1)
        .min(u32::MAX as u64) as u32;
    let page = page.min(total_pages);
    let offset = (page.saturating_sub(1) as u64 * page_size as u64).min(i64::MAX as u64) as i64;
    let mut query_params = params;
    query_params.push(SqlValue::Integer(page_size as i64));
    query_params.push(SqlValue::Integer(offset));
    let service_tier_select = match request_logs_has_service_tier_column(&conn) {
        Ok(true) => "service_tier",
        Ok(false) => "'' AS service_tier",
        Err(error) => {
            logger::log_codex_api_warn(&format!(
                "检查 API 服务日志 service_tier 列失败，本次查询未完成: {}",
                error
            ));
            return Err(error.to_string());
        }
    };
    let reasoning_effort_select = match request_logs_has_column(&conn, "reasoning_effort") {
        Ok(true) => "reasoning_effort",
        Ok(false) => "'' AS reasoning_effort",
        Err(error) => {
            logger::log_codex_api_warn(&format!(
                "检查 API 服务日志 reasoning_effort 列失败，本次查询未完成: {}",
                error
            ));
            return Err(error.to_string());
        }
    };
    let service_tier_evidence_select = request_logs_service_tier_evidence_select(&conn)?;
    let proxy_route_select = request_logs_proxy_route_select(&conn)?;
    let first_response_select = request_logs_first_response_select(&conn)?;
    let input_characters_select = request_logs_input_characters_select(&conn)?;
    let output_generation_select = request_logs_output_generation_select(&conn)?;
    let authorization_fallback_select = request_logs_authorization_fallback_select(&conn)?;
    let list_sql = format!(
        r#"
        {audit_cte}
        SELECT
            timestamp,
            request_id,
            account_id,
            email,
            api_key_id,
            api_key_label,
            client_instance_id,
            request_connection_sources.peer_ip,
            request_connection_sources.source_kind,
            model_id,
            requested_model,
            upstream_model,
            gateway_mode,
            request_kind,
            {service_tier_select},
            {reasoning_effort_select},
            {service_tier_evidence_select},
            {proxy_route_select},
            {authorization_fallback_select},
            {first_response_select}, {output_generation_select}, {input_characters_select},
            turn_state_length,
            turn_state_class,
            success,
            http_status,
            error_category,
            error_message,
            latency_ms,
            input_tokens,
            output_tokens,
            total_tokens,
            cached_tokens,
            reasoning_tokens,
            token_breakdown_json,
            estimated_cost_usd,
            model_pricing_version,
            input_usd_per_million,
            output_usd_per_million,
            cached_input_usd_per_million
        FROM request_logs LEFT JOIN request_connection_sources
            ON request_connection_sources.log_id = request_logs.id {}
        ORDER BY timestamp DESC, id DESC
        LIMIT ? OFFSET ?
        "#,
        where_sql
    );
    let mut stmt = match conn.prepare(list_sql.as_str()) {
        Ok(stmt) => stmt,
        Err(error) => {
            logger::log_codex_api_warn(&format!(
                "准备 API 服务请求日志查询失败，本次查询未完成: {}",
                error
            ));
            return Err(error.to_string());
        }
    };
    let rows = match stmt.query_map(params_from_iter(query_params), usage_event_from_row) {
        Ok(rows) => rows,
        Err(error) => {
            logger::log_codex_api_warn(&format!(
                "查询 API 服务请求日志失败，本次查询未完成: {}",
                error
            ));
            return Err(error.to_string());
        }
    };
    let events = match rows.collect::<Result<Vec<_>, _>>() {
        Ok(events) => events,
        Err(error) => {
            logger::log_codex_api_warn(&format!(
                "解析 API 服务请求日志失败，本次查询未完成: {}",
                error
            ));
            return Err(error.to_string());
        }
    };

    Ok(CodexLocalAccessUsageEventPage {
        events,
        total,
        page,
        page_size,
        total_pages,
    })
    })
}

pub async fn query_local_access_usage_events(
    page: u32,
    page_size: u32,
    stats_range: Option<String>,
    start_at: Option<i64>,
    end_at: Option<i64>,
    model_query: Option<String>,
    account_query: Option<String>,
    account_name_matches: Option<Vec<String>>,
    account_id: Option<String>,
    api_key_id: Option<String>,
    api_key_query: Option<String>,
    instance_query: Option<String>,
    session_query: Option<String>,
    gateway_mode: Option<CodexLocalAccessGatewayMode>,
    request_kind: Option<CodexLocalAccessRequestKind>,
    success: Option<bool>,
    error_category: Option<String>,
    min_total_tokens: Option<i64>,
    account_ids: Option<Vec<String>>,
    source_kind: Option<String>,
    peer_ip: Option<String>,
) -> Result<CodexLocalAccessUsageEventPage, String> {
    let permit=report_query_slots().clone().try_acquire_owned().map_err(|_|crate::modules::background_maintenance::busy_message())?;
    ensure_runtime_loaded_without_start().await?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit=permit;
        let conn = open_local_access_logs_db().inspect_err(|error| {
            logger::log_codex_api_warn(&format!("API 服务请求日志数据库不可用，本次查询未完成: {error}"));
        })?;
        query_local_access_usage_events_blocking(
            &conn,
            page,
            page_size,
            stats_range,
            start_at,
            end_at,
            model_query,
            account_query,
            account_name_matches,
            account_id,
            api_key_id,
            api_key_query,
            instance_query,
            session_query,
            gateway_mode,
            request_kind,
            success,
            error_category,
            min_total_tokens,
            account_ids,
            RequestConnectionSourceFilter { kind: source_kind, peer_ip },
        )
    })
    .await
    .map_err(|e| format!("查询 API 服务请求日志任务失败: {}", e))?
}

fn query_local_access_stats_window_blocking(
    start_at: i64,
    end_at: i64,
) -> Result<CodexLocalAccessStatsWindow, String> {
    if start_at < 0 || end_at < start_at {
        return Err("统计时间范围无效：结束时间必须不早于开始时间".to_string());
    }
    let conn = open_local_access_logs_db()?;
    ensure_request_log_error_maintenance_started();
    if !REQUEST_USAGE_ROLLUP.ready(&conn) { schedule_request_rollup_backfill(); }
    let categories_ready = conn.query_row("SELECT complete FROM request_log_maintenance WHERE name='error_category'", [], |r| r.get::<_,bool>(0)).unwrap_or(false);
    if categories_ready {
        return with_request_log_sql_budget(&conn, ACCOUNT_WINDOW_QUERY_BUDGET, || {
            let tx = conn.unchecked_transaction().map_err(|error| error.to_string())?;
            let mut window = read_rollup_window(&tx, start_at, end_at)?;
            attach_input_text_stats(&tx, start_at, end_at, &mut window)?;
            Ok(window)
        });
    }
    let transaction = conn.unchecked_transaction().map_err(|error| error.to_string())?;
    let conn = &transaction;
    let service_tier_select = if request_logs_has_service_tier_column(&conn)
        .map_err(|e| format!("检查 API 服务日志 service_tier 列失败: {}", e))?
    {
        "service_tier"
    } else {
        "'' AS service_tier"
    };
    let reasoning_effort_select = if request_logs_has_column(&conn, "reasoning_effort")
        .map_err(|e| format!("检查 API 服务日志 reasoning_effort 列失败: {}", e))?
    {
        "reasoning_effort"
    } else {
        "'' AS reasoning_effort"
    };
    let service_tier_evidence_select = request_logs_service_tier_evidence_select(&conn)?;
    let proxy_route_select = request_logs_proxy_route_select(&conn)?;
    let first_response_select = request_logs_first_response_select(&conn)?;
    let input_characters_select = request_logs_input_characters_select(&conn)?;
    let output_generation_select = request_logs_output_generation_select(&conn)?;
    let sql = format!(
        r#"SELECT timestamp, request_id, account_id, email, api_key_id, api_key_label,
                  client_instance_id, model_id, requested_model, upstream_model, gateway_mode, request_kind, {service_tier_select}, {reasoning_effort_select}, {service_tier_evidence_select}, {proxy_route_select},
            {first_response_select}, {output_generation_select}, {input_characters_select}, turn_state_length, turn_state_class, success,
                  http_status, error_category, error_message, latency_ms, input_tokens,
                  output_tokens, total_tokens, cached_tokens, reasoning_tokens, token_breakdown_json,
                  estimated_cost_usd, model_pricing_version, input_usd_per_million,
                  output_usd_per_million, cached_input_usd_per_million
           FROM request_logs
           WHERE timestamp >= ?1 AND timestamp <= ?2
           ORDER BY timestamp ASC, id ASC"#
    );
    let mut statement = conn
        .prepare(sql.as_str())
        .map_err(|e| format!("准备 API 服务统计查询失败: {}", e))?;
    let mut window = empty_stats_window(start_at, start_at);
    let hourly_trend = end_at.saturating_sub(start_at) <= 36 * 60 * 60 * 1000;
    let mut trend = HashMap::new();
    let rows = statement
        .query_map(params![start_at, end_at], usage_event_from_row)
        .map_err(|e| format!("查询 API 服务统计失败: {}", e))?;
    for row in rows {
        let event = row.map_err(|e| format!("解析 API 服务统计失败: {}", e))?;
        apply_usage_event_to_window(&mut window, &event);
        apply_usage_event_to_trend(&mut trend, &event, hourly_trend);
    }
    sort_usage_accounts(&mut window.accounts);
    sort_usage_models(&mut window.models);
    sort_usage_api_keys(&mut window.api_keys);
    let mut trend = trend.into_values().collect::<Vec<_>>();
    trend.sort_by_key(|point| point.bucket_start);
    window.trend = trend;
    window.trend_hourly = hourly_trend;
    attach_input_text_stats(conn, start_at, end_at, &mut window)?;
    Ok(window)
}

pub async fn query_local_access_stats_window(
    start_at: i64,
    end_at: i64,
) -> Result<CodexLocalAccessStatsWindow, String> {
    let permit=report_query_slots().clone().try_acquire_owned().map_err(|_|crate::modules::background_maintenance::busy_message())?;
    ensure_runtime_loaded_without_start().await?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit=permit;
        query_local_access_stats_window_blocking(start_at, end_at)
    })
    .await
    .map_err(|e| format!("统计 API 服务时间范围任务失败: {}", e))?
}


include!("codex_local_access_usage_rollup.rs");
include!("codex_local_access_monthly_token_alert.rs");

fn apply_usage_event_to_stats(
    stats: &mut CodexLocalAccessStats,
    event: &CodexLocalAccessUsageEvent,
) {
    let usage = UsageCapture {
        input_tokens: event.input_tokens,
        output_tokens: event.output_tokens,
        total_tokens: event.total_tokens,
        cached_tokens: event.cached_tokens,
        reasoning_tokens: event.reasoning_tokens,
        token_breakdown: event.token_breakdown.clone(),
    };
    apply_usage_stats(
        &mut stats.totals,
        event.request_kind,
        event.success,
        Some(event.error_category.as_str()),
        event.latency_ms,
        Some(&usage),
        event.estimated_cost_usd,
    );
    upsert_account_usage_stats(
        &mut stats.accounts,
        Some(event.account_id.as_str()),
        Some(event.email.as_str()),
        event.request_kind,
        event.success,
        Some(event.error_category.as_str()),
        event.latency_ms,
        Some(&usage),
        event.estimated_cost_usd,
        event.timestamp,
    );
    upsert_model_usage_stats(
        &mut stats.models,
        Some(event.model_id.as_str()),
        event.request_kind,
        event.success,
        Some(event.error_category.as_str()),
        event.latency_ms,
        Some(&usage),
        event.estimated_cost_usd,
        event.timestamp,
    );
    upsert_api_key_usage_stats(
        &mut stats.api_keys,
        Some(event.api_key_id.as_str()),
        Some(event.api_key_label.as_str()),
        event.request_kind,
        event.success,
        Some(event.error_category.as_str()),
        event.latency_ms,
        Some(&usage),
        event.estimated_cost_usd,
        event.timestamp,
    );
    if event.timestamp > 0 {
        stats.since = if stats.since <= 0 {
            event.timestamp
        } else {
            stats.since.min(event.timestamp)
        };
        stats.updated_at = stats.updated_at.max(event.timestamp);
    }
    push_recent_usage_event(&mut stats.events, event.clone());
}

fn rebuild_stats_from_request_logs() -> Result<CodexLocalAccessStats, String> {
    let now = now_ms();
    let mut stats = empty_stats_snapshot();
    stats.since = 0;
    stats.updated_at = 0;
    stats.totals = CodexLocalAccessUsageStats::default();
    stats.accounts.clear();
    stats.models.clear();
    stats.api_keys.clear();
    stats.events.clear();
    ensure_stats_windows_current(&mut stats, now);
    for_each_local_access_usage_event_since(0, |event| {
        apply_usage_event_to_stats(&mut stats, &event);
        apply_usage_event_to_current_windows(&mut stats, &event, now);
        Ok(())
    })?;
    sort_stats_rows(&mut stats);
    if stats.since <= 0 {
        stats.since = now;
    }
    stats.updated_at = stats.updated_at.max(now);
    Ok(stats)
}

fn reprice_request_logs_for_collection(
    conn: &mut Connection,
    collection: &CodexLocalAccessCollection,
) -> Result<usize, String> {
    reprice_request_logs_with_model_ids(conn, Some(collection), None).map(|changes| changes.len())
}

#[cfg(test)]
fn append_usage_event(
    events: &mut Vec<CodexLocalAccessUsageEvent>,
    now: i64,
    request_id: Option<&str>,
    account_id: Option<&str>,
    account_email: Option<&str>,
    api_key_id: Option<&str>,
    api_key_label: Option<&str>,
    client_instance_id: Option<&str>,
    model_id: Option<&str>,
    gateway_mode: Option<CodexLocalAccessGatewayMode>,
    request_kind: CodexLocalAccessRequestKind,
    service_tier: Option<&str>,
    reasoning_effort: Option<&str>,
    requested_model: Option<&str>,
    upstream_model: Option<&str>,
    success: bool,
    http_status: Option<u16>,
    error_category: Option<&str>,
    error_message: Option<&str>,
    latency_ms: u64,
    usage: Option<&UsageCapture>,
    pricing: Option<&CodexLocalAccessModelPricing>,
    model_pricing_version: u64,
    estimated_cost_usd: f64,
) -> CodexLocalAccessUsageEvent {
    append_usage_event_with_meta(
        events,
        now,
        request_id,
        account_id,
        account_email,
        api_key_id,
        api_key_label,
        client_instance_id,
        model_id,
        gateway_mode,
        request_kind,
        service_tier,
        reasoning_effort,
        requested_model,
        upstream_model,
        success,
        http_status,
        error_category,
        error_message,
        latency_ms,
        usage,
        pricing,
        model_pricing_version,
        estimated_cost_usd,
        None,
    )
}

fn append_usage_event_with_meta(
    events: &mut Vec<CodexLocalAccessUsageEvent>,
    now: i64,
    request_id: Option<&str>,
    account_id: Option<&str>,
    account_email: Option<&str>,
    api_key_id: Option<&str>,
    api_key_label: Option<&str>,
    client_instance_id: Option<&str>,
    model_id: Option<&str>,
    gateway_mode: Option<CodexLocalAccessGatewayMode>,
    request_kind: CodexLocalAccessRequestKind,
    service_tier: Option<&str>,
    reasoning_effort: Option<&str>,
    requested_model: Option<&str>,
    upstream_model: Option<&str>,
    success: bool,
    http_status: Option<u16>,
    error_category: Option<&str>,
    error_message: Option<&str>,
    latency_ms: u64,
    usage: Option<&UsageCapture>,
    pricing: Option<&CodexLocalAccessModelPricing>,
    model_pricing_version: u64,
    estimated_cost_usd: f64,
    proxy_route: Option<&CodexLocalAccessProxyRoute>,
) -> CodexLocalAccessUsageEvent {
    let usage = usage.cloned().unwrap_or_default();
    let model_id = model_id.unwrap_or_default().trim().to_string();
    let event = CodexLocalAccessUsageEvent {
        local_rejection: false,
        rejection_diagnostics: None,
        connection_source: None,
        budget_settlement: None,
        authorization_route: None,
        authorization_fallback: None,
        service_tier_adaptation: None,
        timestamp: now,
        request_id: request_id.unwrap_or_default().trim().to_string(),
        account_id: account_id.unwrap_or_default().trim().to_string(),
        email: account_email.unwrap_or_default().trim().to_string(),
        api_key_id: api_key_id.unwrap_or_default().trim().to_string(),
        api_key_label: api_key_label.unwrap_or_default().trim().to_string(),
        client_instance_id: client_instance_id.unwrap_or_default().trim().to_string(),
        proxy_route: proxy_route.cloned(),
        requested_model: requested_model
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(model_id.as_str())
            .to_string(),
        upstream_model: upstream_model
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(model_id.as_str())
            .to_string(),
        model_id,
        gateway_mode,
        request_kind,
        requested_service_tier: None,
        response_service_tier: None,
        service_tier: service_tier
            .and_then(normalize_proxy_service_tier)
            .map(str::to_string),
        reasoning_effort: reasoning_effort
            .and_then(normalize_recorded_reasoning_effort)
            .map(str::to_string),
        success,
        http_status,
        error_category: error_category.unwrap_or_default().trim().to_string(),
        error_message: error_message.unwrap_or_default().trim().to_string(),
        latency_ms,
        first_response_ms: cached_request_first_response(request_id),
        output_generation_ms: None,
        input_text_characters: None,
        input_tokens: usage.input_tokens,
        output_tokens: usage.output_tokens,
        total_tokens: usage.total_tokens,
        cached_tokens: usage.cached_tokens,
        reasoning_tokens: usage.reasoning_tokens,
        token_breakdown: usage.token_breakdown.clone(),
        estimated_cost_usd,
        model_pricing_version: model_pricing_version.max(DEFAULT_MODEL_PRICING_VERSION),
        input_usd_per_million: pricing
            .map(|item| item.input_usd_per_million)
            .unwrap_or_default(),
        output_usd_per_million: pricing
            .map(|item| item.output_usd_per_million)
            .unwrap_or_default(),
        cached_input_usd_per_million: pricing.and_then(|item| item.cached_input_usd_per_million),
    };
    push_recent_usage_event(events, event.clone());
    event
}

fn push_recent_usage_event(
    events: &mut Vec<CodexLocalAccessUsageEvent>,
    event: CodexLocalAccessUsageEvent,
) {
    events.push(event);
    if events.len() > STATE_RECENT_USAGE_EVENT_LIMIT {
        let remove_count = events.len() - STATE_RECENT_USAGE_EVENT_LIMIT;
        events.drain(..remove_count);
    }
}

fn apply_usage_event_to_window(
    window: &mut CodexLocalAccessStatsWindow,
    event: &CodexLocalAccessUsageEvent,
) {
    let usage = UsageCapture {
        input_tokens: event.input_tokens,
        output_tokens: event.output_tokens,
        total_tokens: event.total_tokens,
        cached_tokens: event.cached_tokens,
        reasoning_tokens: event.reasoning_tokens,
        token_breakdown: event.token_breakdown.clone(),
    };
    apply_usage_stats(
        &mut window.totals,
        event.request_kind,
        event.success,
        Some(event.error_category.as_str()),
        event.latency_ms,
        Some(&usage),
        event.estimated_cost_usd,
    );
    upsert_account_usage_stats(
        &mut window.accounts,
        Some(event.account_id.as_str()),
        Some(event.email.as_str()),
        event.request_kind,
        event.success,
        Some(event.error_category.as_str()),
        event.latency_ms,
        Some(&usage),
        event.estimated_cost_usd,
        event.timestamp,
    );
    upsert_model_usage_stats(
        &mut window.models,
        Some(event.model_id.as_str()),
        event.request_kind,
        event.success,
        Some(event.error_category.as_str()),
        event.latency_ms,
        Some(&usage),
        event.estimated_cost_usd,
        event.timestamp,
    );
    upsert_api_key_usage_stats(
        &mut window.api_keys,
        Some(event.api_key_id.as_str()),
        Some(event.api_key_label.as_str()),
        event.request_kind,
        event.success,
        Some(event.error_category.as_str()),
        event.latency_ms,
        Some(&usage),
        event.estimated_cost_usd,
        event.timestamp,
    );
    window.updated_at = window.updated_at.max(event.timestamp);
}

fn usage_trend_bucket_start(timestamp: i64, hourly: bool) -> i64 {
    let local = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(timestamp)
        .unwrap_or_else(chrono::Utc::now)
        .with_timezone(&Local);
    if !hourly {
        return local_date_start_ms(local.date_naive());
    }
    let hour = local
        .date_naive()
        .and_hms_opt(local.hour(), 0, 0)
        .expect("a local hour must be valid");
    match Local.from_local_datetime(&hour) {
        LocalResult::Single(value) => value.timestamp_millis(),
        LocalResult::Ambiguous(first, second) => {
            first.timestamp_millis().min(second.timestamp_millis())
        }
        LocalResult::None => local_date_start_ms(local.date_naive()),
    }
}

fn apply_usage_event_to_trend(
    trend: &mut HashMap<i64, CodexLocalAccessUsageTrendPoint>,
    event: &CodexLocalAccessUsageEvent,
    hourly: bool,
) {
    let bucket_start = usage_trend_bucket_start(event.timestamp, hourly);
    let point = trend
        .entry(bucket_start)
        .or_insert_with(|| CodexLocalAccessUsageTrendPoint {
            bucket_start,
            usage: CodexLocalAccessUsageStats::default(),
        });
    let usage = UsageCapture {
        input_tokens: event.input_tokens,
        output_tokens: event.output_tokens,
        total_tokens: event.total_tokens,
        cached_tokens: event.cached_tokens,
        reasoning_tokens: event.reasoning_tokens,
        token_breakdown: event.token_breakdown.clone(),
    };
    apply_usage_stats(
        &mut point.usage,
        event.request_kind,
        event.success,
        Some(event.error_category.as_str()),
        event.latency_ms,
        Some(&usage),
        event.estimated_cost_usd,
    );
}

fn ensure_stats_windows_current(stats: &mut CodexLocalAccessStats, now: i64) {
    let (day_since, week_since, month_since) = local_calendar_window_starts(now);
    let updated_at = stats.updated_at.max(now);
    if stats.daily.since != day_since {
        stats.daily = empty_stats_window(day_since, updated_at);
    }
    if stats.weekly.since != week_since {
        stats.weekly = empty_stats_window(week_since, updated_at);
    }
    if stats.monthly.since != month_since {
        stats.monthly = empty_stats_window(month_since, updated_at);
    }
}

fn apply_usage_event_to_current_windows(
    stats: &mut CodexLocalAccessStats,
    event: &CodexLocalAccessUsageEvent,
    now: i64,
) {
    ensure_stats_windows_current(stats, now);
    if event.timestamp >= stats.monthly.since {
        apply_usage_event_to_window(&mut stats.monthly, event);
    }
    if event.timestamp >= stats.weekly.since {
        apply_usage_event_to_window(&mut stats.weekly, event);
    }
    if event.timestamp >= stats.daily.since {
        apply_usage_event_to_window(&mut stats.daily, event);
    }
}

fn apply_snapshot_usage_event_to_current_windows(
    stats: &mut CodexLocalAccessStats,
    mut event: CodexLocalAccessUsageEvent,
    now: i64,
) {
    normalize_request_log_event_category(&mut event);
    apply_usage_event_to_current_windows(stats, &event, now);
    push_recent_usage_event(&mut stats.events, event);
}

fn load_stats_windows_and_recent_events_from_conn(
    conn: &Connection,
    now: i64,
) -> Result<
    (
        CodexLocalAccessStatsWindow,
        CodexLocalAccessStatsWindow,
        CodexLocalAccessStatsWindow,
        Vec<CodexLocalAccessUsageEvent>,
    ),
    String,
> {
    let (day_since, week_since, month_since) = local_calendar_window_starts(now);
    let categories_ready=conn.query_row("SELECT complete FROM request_log_maintenance WHERE name='error_category'",[],|r|r.get::<_,bool>(0)).unwrap_or(false);
    if categories_ready && REQUEST_USAGE_ROLLUP.ready(conn) {
        let daily=query_rollup_window(conn,day_since,i64::MAX/2)?;
        let weekly=query_rollup_window(conn,week_since,i64::MAX/2)?;
        let monthly=query_rollup_window(conn,month_since,i64::MAX/2)?;
        let mut recent=Vec::with_capacity(STATE_RECENT_USAGE_EVENT_LIMIT);
        for_each_usage_event_from_conn(conn,week_since.min(month_since),Some(STATE_RECENT_USAGE_EVENT_LIMIT),|event| { recent.push(event); Ok(()) })?;
        return Ok((daily,weekly,monthly,recent));
    }
    let mut daily = empty_stats_window(day_since, day_since);
    let mut weekly = empty_stats_window(week_since, week_since);
    let mut monthly = empty_stats_window(month_since, month_since);
    let mut recent_events = Vec::with_capacity(STATE_RECENT_USAGE_EVENT_LIMIT);

    for_each_local_access_usage_event_since_from_conn(
        conn,
        week_since.min(month_since),
        |event| {
            if event.timestamp >= month_since {
                apply_usage_event_to_window(&mut monthly, &event);
            }
            if event.timestamp >= week_since {
                apply_usage_event_to_window(&mut weekly, &event);
            }
            if event.timestamp >= day_since {
                apply_usage_event_to_window(&mut daily, &event);
            }
            push_recent_usage_event(&mut recent_events, event);
            Ok(())
        },
    )?;

    for window in [&mut daily, &mut weekly, &mut monthly] {
        sort_usage_accounts(&mut window.accounts);
        sort_usage_models(&mut window.models);
        sort_usage_api_keys(&mut window.api_keys);
    }
    Ok((daily, weekly, monthly, recent_events))
}

fn load_stats_windows_and_recent_events(
    now: i64,
) -> Result<
    (
        CodexLocalAccessStatsWindow,
        CodexLocalAccessStatsWindow,
        CodexLocalAccessStatsWindow,
        Vec<CodexLocalAccessUsageEvent>,
    ),
    String,
> {
    let conn = open_local_access_logs_db()?;
    load_stats_windows_and_recent_events_from_conn(&conn, now)
}

fn recompute_time_windows(stats: &mut CodexLocalAccessStats, now: i64) {
    let (day_since, week_since, month_since) = local_calendar_window_starts(now);

    trim_recent_events(&mut stats.events, week_since.min(month_since));

    let mut daily = empty_stats_window(day_since, stats.updated_at.max(day_since));
    let mut weekly = empty_stats_window(week_since, stats.updated_at.max(week_since));
    let mut monthly = empty_stats_window(month_since, stats.updated_at.max(month_since));

    for event in &stats.events {
        if event.timestamp >= month_since {
            apply_usage_event_to_window(&mut monthly, event);
        }
        if event.timestamp >= week_since {
            apply_usage_event_to_window(&mut weekly, event);
        }
        if event.timestamp >= day_since {
            apply_usage_event_to_window(&mut daily, event);
        }
    }

    sort_usage_accounts(&mut daily.accounts);
    sort_usage_accounts(&mut weekly.accounts);
    sort_usage_accounts(&mut monthly.accounts);
    sort_usage_models(&mut daily.models);
    sort_usage_models(&mut weekly.models);
    sort_usage_models(&mut monthly.models);
    sort_usage_api_keys(&mut daily.api_keys);
    sort_usage_api_keys(&mut weekly.api_keys);
    sort_usage_api_keys(&mut monthly.api_keys);

    stats.daily = daily;
    stats.weekly = weekly;
    stats.monthly = monthly;
}

fn apply_cost_delta(target: &mut CodexLocalAccessUsageStats, delta: f64) {
    if !delta.is_finite() || delta == 0.0 {
        return;
    }
    target.estimated_cost_usd = (target.estimated_cost_usd + delta).max(0.0);
}

fn apply_cost_delta_to_stats_list<T, F, G>(
    items: &mut [T],
    key: &str,
    delta: f64,
    key_for: F,
    usage_for: G,
) where
    F: Fn(&T) -> &str,
    G: Fn(&mut T) -> &mut CodexLocalAccessUsageStats,
{
    let Some(item) = items.iter_mut().find(|item| key_for(item) == key) else {
        return;
    };
    apply_cost_delta(usage_for(item), delta);
}

fn apply_cost_delta_to_window(
    window: &mut CodexLocalAccessStatsWindow,
    change: &RequestLogRepriceChange,
) {
    apply_cost_delta(&mut window.totals, change.estimated_cost_delta_usd);
    apply_cost_delta_to_stats_list(
        &mut window.accounts,
        change.account_id.as_str(),
        change.estimated_cost_delta_usd,
        |item| item.account_id.as_str(),
        |item| &mut item.usage,
    );
    apply_cost_delta_to_stats_list(
        &mut window.models,
        change.model_id.as_str(),
        change.estimated_cost_delta_usd,
        |item| item.model_id.as_str(),
        |item| &mut item.usage,
    );
    apply_cost_delta_to_stats_list(
        &mut window.api_keys,
        change.api_key_id.as_str(),
        change.estimated_cost_delta_usd,
        |item| item.api_key_id.as_str(),
        |item| &mut item.usage,
    );
}

fn apply_reprice_changes_to_stats(
    stats: &mut CodexLocalAccessStats,
    changes: &[RequestLogRepriceChange],
) {
    if changes.is_empty() {
        return;
    }

    let now = now_ms();
    let (day_since, week_since, month_since) = local_calendar_window_starts(now);
    let event_indexes =
        stats
            .events
            .iter()
            .enumerate()
            .fold(HashMap::new(), |mut indexes, (index, event)| {
                indexes
                    .entry(local_access_log_event_key(event))
                    .or_insert(index);
                indexes
            });

    for change in changes {
        apply_cost_delta(&mut stats.totals, change.estimated_cost_delta_usd);
        apply_cost_delta_to_stats_list(
            &mut stats.accounts,
            change.account_id.as_str(),
            change.estimated_cost_delta_usd,
            |item| item.account_id.as_str(),
            |item| &mut item.usage,
        );
        apply_cost_delta_to_stats_list(
            &mut stats.models,
            change.model_id.as_str(),
            change.estimated_cost_delta_usd,
            |item| item.model_id.as_str(),
            |item| &mut item.usage,
        );
        apply_cost_delta_to_stats_list(
            &mut stats.api_keys,
            change.api_key_id.as_str(),
            change.estimated_cost_delta_usd,
            |item| item.api_key_id.as_str(),
            |item| &mut item.usage,
        );

        if change.timestamp >= month_since {
            apply_cost_delta_to_window(&mut stats.monthly, change);
        }
        if change.timestamp >= week_since {
            apply_cost_delta_to_window(&mut stats.weekly, change);
        }
        if change.timestamp >= day_since {
            apply_cost_delta_to_window(&mut stats.daily, change);
        }

        if let Some(index) = event_indexes.get(change.event_key.as_str()) {
            if let Some(event) = stats.events.get_mut(*index) {
                apply_cost_delta_to_event(event, change.estimated_cost_delta_usd);
            }
        }
    }

    stats.updated_at = stats.updated_at.max(now);
    sort_usage_accounts(&mut stats.accounts);
    sort_usage_models(&mut stats.models);
    sort_usage_api_keys(&mut stats.api_keys);
    sort_usage_accounts(&mut stats.daily.accounts);
    sort_usage_models(&mut stats.daily.models);
    sort_usage_api_keys(&mut stats.daily.api_keys);
    sort_usage_accounts(&mut stats.weekly.accounts);
    sort_usage_models(&mut stats.weekly.models);
    sort_usage_api_keys(&mut stats.weekly.api_keys);
    sort_usage_accounts(&mut stats.monthly.accounts);
    sort_usage_models(&mut stats.monthly.models);
    sort_usage_api_keys(&mut stats.monthly.api_keys);
}

#[cfg(test)]
#[path = "codex_local_access_tests_proxy_route_storage.rs"]
mod proxy_route_storage_tests;

#[cfg(test)]
mod official_service_tier_adaptation_tests {
    use super::*;

    fn attempt(route: &str, adaptation: bool) -> CodexLocalAccessRequestAttempt {
        CodexLocalAccessRequestAttempt {
            authorization_route: Some(route.into()),
            transport: "http".into(),
            service_tier_adaptation: adaptation.then(|| crate::models::codex_local_access::CodexLocalAccessServiceTierAdaptation {
                requested_tier: "priority".into(), sent_tier: "default".into(), reason: "official_default_only".into(),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn official_service_tier_summary_uses_final_route_and_validates_recorded_metadata() {
        let official = attempt("official", true);
        let local = attempt("local_gateway", false);
        let encode = |items: Vec<CodexLocalAccessRequestAttempt>| serde_json::to_string(&items).unwrap();
        assert!(service_tier_adaptation_from_attempts_json(&encode(vec![official.clone()])).is_some());
        assert!(service_tier_adaptation_from_attempts_json(&encode(vec![official.clone(), local])).is_none());
        let mut invalid = official.clone();
        invalid.service_tier_adaptation.as_mut().unwrap().sent_tier = "priority".into();
        assert!(service_tier_adaptation_from_attempts_json(&encode(vec![invalid])).is_none());
        let mut skipped_local = attempt("local_gateway", false); skipped_local.transport = "preflight".into();
        assert!(service_tier_adaptation_from_attempts_json(&encode(vec![official, skipped_local])).is_some());
    }
}

#[cfg(test)]
mod session_filter_tests {
    use super::*;

    #[test]
    fn request_logs_account_filter_combines_matching_names_with_legacy_text_search() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE request_logs(account_id TEXT, email TEXT);
             INSERT INTO request_logs VALUES
               ('first', 'one@example.com'), ('second', 'two@example.com'),
               ('team', 'provider@example.com'), ('second-copy', 'other@example.com');",
        ).unwrap();
        let mut clauses = Vec::new();
        let mut params = Vec::new();
        push_account_log_filter(
            &mut clauses,
            &mut params,
            Some("provider".into()),
            &["first".into(), "second".into()],
        ).unwrap();
        let query = format!(
            "SELECT account_id FROM request_logs WHERE {} ORDER BY account_id",
            clauses.join(" AND "),
        );
        let mut stmt = conn.prepare(&query).unwrap();
        let ids: Vec<String> = stmt
            .query_map(params_from_iter(params), |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(ids, ["first", "second", "team"]);
    }

    #[test]
    fn request_logs_filter_exact_chat_or_threadless_session_before_pagination() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE request_logs(request_id TEXT); CREATE TABLE request_diagnostics(request_id TEXT PRIMARY KEY, client_identity_captured INTEGER, client_thread_id TEXT, client_session_id TEXT);
            INSERT INTO request_logs VALUES ('one'),('two'),('prefix'),('unknown'),('shared'),('missing');
            INSERT INTO request_diagnostics VALUES ('one',1,'CHAT-A','shared'),('two',1,NULL,'chat-a'),('prefix',1,'chat-ab',NULL),('unknown',0,'chat-a',NULL),('shared',1,'other','chat-a');").unwrap();
        let mut clauses = Vec::new();
        let mut params = Vec::new();
        push_session_filter(&mut clauses, &mut params, Some(" chat-a ".into()), false);
        let predicate = clauses.join(" AND ");
        let count: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM request_logs WHERE {predicate}"), params_from_iter(params.clone()), |r| r.get(0)).unwrap();
        assert_eq!(count, 2);
        let second: String = conn.query_row(&format!("SELECT request_id FROM request_logs WHERE {predicate} ORDER BY request_id LIMIT 1 OFFSET 1"), params_from_iter(params), |r| r.get(0)).unwrap();
        assert_eq!(second, "two");
        clauses.clear();
        let mut params = Vec::new();
        push_session_filter(&mut clauses, &mut params, Some(" ".into()), false);
        assert!(clauses.is_empty());
        assert!(params.is_empty());
    }
}
