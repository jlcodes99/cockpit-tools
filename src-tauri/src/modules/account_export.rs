//! The backup keeps each platform’s existing format. A report travels alongside it in
//! IPC, never inside the saved file or a logged error.
use serde::Serialize;
use std::collections::HashSet;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub json: String,
    pub requested_ids: Vec<String>,
    pub exported: usize,
    // Some public formats deliberately omit IDs. Keep the correspondence
    // out of the backup and in exactly the serialized row order.
    pub exported_ids: Vec<String>,
    pub excluded_ids: Vec<String>,
    pub failed_ids: Vec<String>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Response {
    Detailed(Report),
    Json(String),
}

impl Report {
    pub fn response(self, include_report: bool) -> Result<Response, String> {
        if include_report {
            Ok(Response::Detailed(self))
        } else if !self.failed_ids.is_empty() {
            Err(super::i18n::translate(
                &super::config::get_user_config().language,
                "common.accountExport.incomplete",
                &[("count", &self.failed_ids.len().to_string())],
            ))
        } else {
            Ok(Response::Json(self.json))
        }
    }
}

pub(crate) fn collect<T: Serialize>(
    ids: &[String],
    load: impl Fn(&str) -> Option<T>,
    inspect: impl Fn(&T) -> (&str, bool),
) -> Result<Report, String> {
    let mut seen = HashSet::new();
    let mut accounts = Vec::new();
    let mut exported_ids = Vec::new();
    let mut requested_ids = Vec::new();
    let mut failed_ids = Vec::new();
    let mut excluded_ids = Vec::new();
    for id in ids {
        if !seen.insert(id) {
            continue;
        }
        requested_ids.push(id.clone());
        let Some(account) = load(id) else {
            failed_ids.push(id.clone());
            continue;
        };
        let (actual, allowed) = inspect(&account);
        if actual != id {
            failed_ids.push(id.clone());
        } else if !allowed {
            excluded_ids.push(id.clone());
        } else {
            exported_ids.push(id.clone());
            accounts.push(account);
        }
    }
    Ok(Report {
        json: serde_json::to_string_pretty(&accounts).map_err(|e| format!("序列化失败: {e}"))?,
        exported: accounts.len(),
        exported_ids,
        requested_ids,
        failed_ids,
        excluded_ids,
    })
}

/// Keep the selection anchored to the index. In particular, retrying one
/// missing account should not decrypt every other account for this platform.
pub(crate) fn selection<T>(
    ids: &[String],
    indexed_ids: impl IntoIterator<Item = String>,
    load: impl Fn(&str) -> Option<T>,
    id_of: impl Fn(&T) -> &str,
) -> (Vec<String>, Vec<T>) {
    let mut wanted: HashSet<_> = ids.iter().map(String::as_str).collect();
    let mut requested = ids.to_vec();
    let mut rows = Vec::new();
    for id in indexed_ids {
        if ids.is_empty() {
            requested.push(id.clone());
        } else if !wanted.remove(id.as_str()) {
            continue;
        }
        if let Some(row) = load(&id).filter(|item| id_of(item) == id) {
            rows.push(row);
        }
    }
    (requested, rows)
}

// List-backed providers preserve their own ordering, their existing
// "empty selection = all" contract, and their native backup format.
pub(crate) fn indexed<T: Serialize>(
    ids: &[String],
    rows: Vec<T>,
    id_of: impl Fn(&T) -> &str,
) -> Result<Report, String> {
    indexed_with(ids, rows, id_of, |selected| {
        serde_json::to_string_pretty(&selected).map_err(|e| e.to_string())
    })
}

pub(crate) fn indexed_with<T>(
    ids: &[String],
    mut rows: Vec<T>,
    id_of: impl Fn(&T) -> &str,
    encode: impl FnOnce(Vec<T>) -> Result<String, String>,
) -> Result<Report, String> {
    let mut wanted = HashSet::new();
    let mut requested_ids: Vec<_> = ids
        .iter()
        .filter(|id| wanted.insert(id.as_str()))
        .cloned()
        .collect();
    if !ids.is_empty() {
        rows.retain(|row| wanted.remove(id_of(row)));
    }
    let exported_ids: Vec<_> = rows.iter().map(|row| id_of(row).to_owned()).collect();
    if ids.is_empty() {
        requested_ids.clone_from(&exported_ids);
    }
    let failed_ids = requested_ids
        .iter()
        .filter(|id| wanted.contains(id.as_str()))
        .cloned()
        .collect();
    Ok(Report {
        exported: rows.len(),
        exported_ids,
        requested_ids,
        failed_ids,
        excluded_ids: Vec::new(),
        json: encode(rows)?,
    })
}

#[cfg(test)]
#[test]
fn unreadable_and_deliberately_excluded_are_distinct() {
    let ids = ["ok", "excluded", "wrong", "missing"].map(String::from);
    let report = collect(
        &ids,
        |id| match id {
            "wrong" => Some("other".to_string()),
            "missing" => None,
            id => Some(id.to_owned()),
        },
        |id| (id.as_str(), id != "excluded"),
    )
    .unwrap();
    assert_eq!(report.excluded_ids, ["excluded"]);
    assert_eq!(report.failed_ids, ["wrong", "missing"]);
    assert_eq!(
        serde_json::from_str::<Vec<String>>(&report.json).unwrap(),
        ["ok"]
    );
}

#[cfg(test)]
#[test]
fn indexed_exports_keep_order_and_track_selected_rows_outside_the_backup() {
    let ids = ["missing", "b", "a", "a"].map(String::from);
    let rows = ["a", "b", "c"].map(String::from);
    let report = indexed(&ids, rows.to_vec(), String::as_str).unwrap();
    assert_eq!(report.requested_ids, ["missing", "b", "a"]);
    assert_eq!(report.exported_ids, ["a", "b"]);
    assert_eq!(report.failed_ids, ["missing"]);
    assert!(report.response(false).is_err());
    let all = indexed(&[], rows.to_vec(), String::as_str).unwrap();
    assert_eq!(all.requested_ids, rows);
    assert_eq!(all.exported, 3);
    assert_eq!(
        serde_json::from_str::<Vec<String>>(&all.json).unwrap(),
        rows
    );
}

#[cfg(test)]
#[test]
fn selection_reads_only_the_requested_index_rows_and_never_returns_the_wrong_detail() {
    let rows = || ["ok", "mismatch", "unrelated"].map(String::from);
    let ids = ["ok", "ok", "mismatch", "no-index"].map(String::from);
    let (requested, selected) = selection(
        &ids,
        rows(),
        |id| match id {
            "ok" => Some(id.to_owned()),
            "mismatch" => Some("different".to_string()),
            _ => panic!("unrequested or unindexed read: {id}"),
        },
        String::as_str,
    );
    let result = indexed(&requested, selected, String::as_str).unwrap();
    assert_eq!(result.exported_ids, ["ok"]);
    assert_eq!(result.failed_ids, ["mismatch", "no-index"]);
    let (requested, selected) = selection(
        &[],
        rows(),
        |id| (id != "mismatch").then(|| id.to_owned()),
        String::as_str,
    );
    assert_eq!(
        indexed(&requested, selected, String::as_str)
            .unwrap()
            .failed_ids,
        ["mismatch"]
    );
}
