// Request identity metadata is independent of optional body snapshots. Never
// manufacture a wire ID from an ownership ledger or silently truncate one.
fn normalize_diagnostic_identity(
    captured: &mut bool,
    session: &mut Option<String>,
    thread: &mut Option<String>,
) -> bool {
    if !*captured {
        *session = None;
        *thread = None;
        return false;
    }
    let invalid = [session.as_deref(), thread.as_deref()]
        .into_iter()
        .flatten()
        .any(|id| id.len() > 4096 || id.chars().any(char::is_control));
    if invalid {
        *captured = false;
        *session = None;
        *thread = None;
        return true;
    }
    for id in [session, thread] {
        if id.as_deref() == Some("") {
            *id = None;
        }
    }
    false
}

fn ensure_request_identity_columns(conn: &Connection) -> Result<(), SqliteError> {
    let columns: std::collections::HashSet<String> = {
        let mut statement = conn.prepare("PRAGMA table_info(request_diagnostics)")?;
        let columns = statement
            .query_map([], |row| row.get(1))?
            .collect::<Result<_, _>>()?;
        columns
    };
    // Adding nullable/default columns is a metadata-only migration. Existing
    // records retain their original bodies and explicitly remain uncaptured.
    for (name, definition) in [
        ("client_identity_captured", "INTEGER NOT NULL DEFAULT 0"),
        ("client_session_id", "TEXT"),
        ("client_thread_id", "TEXT"),
        (
            "client_identity_metadata_captured",
            "INTEGER NOT NULL DEFAULT 0",
        ),
        ("client_installation_id", "TEXT"),
        ("client_chatgpt_account_id", "TEXT"),
    ] {
        if !columns.contains(name) {
            conn.execute(
                &format!("ALTER TABLE request_diagnostics ADD COLUMN {name} {definition}"),
                [],
            )?;
        }
    }
    Ok(())
}

fn normalize_diagnostic_account_profile(
    profile: &mut Option<crate::modules::codex_api_identity::InstallationProfile>,
) -> bool {
    let Some(value) = profile.as_ref() else {
        return false;
    };
    let valid = value.version == 1
        && value.revision > 0
        && value.scope.len() == 64
        && value
            .scope
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        && uuid::Uuid::parse_str(&value.installation_id).is_ok_and(|id| {
            id.get_version_num() == 4
                && id.get_variant() == uuid::Variant::RFC4122
                && id.to_string() == value.installation_id
        });
    if !valid {
        *profile = None;
    }
    !valid
}

fn diagnostic_identity_bool_column(row: &rusqlite::Row<'_>, name: &str) -> rusqlite::Result<bool> {
    match row.as_ref().column_index(name) {
        Ok(index) => Ok(row.get::<_, i64>(index)? != 0),
        Err(SqliteError::InvalidColumnName(_)) => Ok(false),
        Err(error) => Err(error),
    }
}

fn diagnostic_identity_text_column(
    row: &rusqlite::Row<'_>,
    name: &str,
) -> rusqlite::Result<Option<String>> {
    match row.as_ref().column_index(name) {
        Ok(index) => row.get(index),
        Err(SqliteError::InvalidColumnName(_)) => Ok(None),
        Err(error) => Err(error),
    }
}
