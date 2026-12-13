//! Borrow individual objects from the original IPC buffer. No second complete
//! JSON tree is needed for a large export or its accounts/items envelope.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{value::RawValue, Value};
use std::time::{Duration, Instant};

#[derive(Serialize, Clone)]
pub(crate) struct Progress {
    current: usize,
    total: usize,
}

#[derive(Deserialize)]
struct Envelope<'a> {
    #[serde(borrow)]
    accounts: Option<&'a RawValue>,
    #[serde(borrow)]
    items: Option<&'a RawValue>,
    #[serde(alias = "accessToken", alias = "token")]
    access_token: Option<&'a RawValue>,
}

fn records(content: &str) -> Result<Vec<&RawValue>, String> {
    let raw: &RawValue = serde_json::from_str(content).map_err(|error| error.to_string())?;
    let array = if raw.get().starts_with('[') {
        raw
    } else {
        if let Ok(envelope) = serde_json::from_str::<Envelope>(raw.get()) {
            if envelope.access_token.is_none() {
                if let Some(items) = envelope.accounts.or(envelope.items) {
                    let entries: Vec<&RawValue> =
                        serde_json::from_str(items.get()).map_err(|error| error.to_string())?;
                    if entries.is_empty() {
                        return Err("导入数组为空".into());
                    }
                    return Ok(entries);
                }
            }
        }
        return Ok(vec![raw]);
    };
    serde_json::from_str(array.get()).map_err(|error| error.to_string())
}

pub(crate) fn save_rows<A: DeserializeOwned>(
    content: &str,
    mut report: impl FnMut(Progress),
    save_record: impl Fn(A) -> Result<A, String>,
    mut save_payload: impl FnMut(Value, usize) -> Result<A, String>,
) -> Result<Vec<A>, String> {
    let rows = records(content)?;
    let total = rows.len();
    let mut saved = Vec::with_capacity(total);
    let mut batch_started = Instant::now();
    let mut bytes = 0usize;
    let mut count = 0;
    if total > 1 {
        report(Progress { current: 0, total });
    }
    for (index, raw) in rows.into_iter().enumerate() {
        // Classify each object independently. A wrapper or malformed sibling
        // must not turn a full backup into a login matched by UID or email.
        let result = match serde_json::from_str::<A>(raw.get()) {
            Ok(record) => save_record(record),
            Err(_) => serde_json::from_str(raw.get())
                .map_err(|error| error.to_string())
                .and_then(|value| save_payload(value, total)),
        };
        let account = match result {
            Ok(account) => account,
            Err(error) => {
                report(Progress {
                    current: saved.len(),
                    total,
                });
                return Err(format!("第 {} 条记录导入失败: {error}", index + 1));
            }
        };
        saved.push(account);
        bytes = bytes.saturating_add(raw.get().len());
        count += 1;
        if count >= 32
            || bytes >= 2 * 1024 * 1024
            || batch_started.elapsed() >= Duration::from_millis(25)
        {
            if saved.len() < total {
                report(Progress {
                    current: saved.len(),
                    total,
                });
                // The individual save has already dropped its account and file locks.
                std::thread::sleep(Duration::from_millis(2));
            }
            batch_started = Instant::now();
            count = 0;
            bytes = 0;
        }
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    struct Row {
        id: usize,
    }

    #[test]
    fn provider_json_import_preserves_exports_and_reports_progress_across_batches() {
        let data = (0..70)
            .map(|id| serde_json::json!({"id": id}))
            .collect::<Vec<_>>();
        let mut messages = Vec::new();
        let rows = save_rows(
            &serde_json::to_string(&data).unwrap(),
            |p| messages.push((p.current, p.total)),
            |row: Row| Ok(row),
            |_, _| panic!("typed export treated as a payload"),
        )
        .unwrap();
        assert_eq!(
            rows.iter().map(|r| r.id).collect::<Vec<_>>(),
            (0..70).collect::<Vec<_>>()
        );
        assert_eq!(messages[0], (0, 70));
        assert!(messages.len() >= 3);
        assert!(messages.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }

    #[test]
    fn provider_json_import_stops_at_the_first_failure_in_wrapped_and_plain_arrays() {
        for source in [
            r#"[{"token":"a"},{},{"token":"c"}]"#,
            r#"{"items":[{"token":"a"},{},{"token":"c"}]}"#,
            r#"{"accounts":[{"token":"a"},{},{"token":"c"}]}"#,
        ] {
            let mut completed = 0;
            let result = save_rows(
                source,
                |p| completed = p.current,
                |_: Row| panic!(),
                |row, _| match row["token"].as_str() {
                    Some("a") => Ok(Row { id: 1 }),
                    None => Err("missing token".into()),
                    _ => panic!("continued after error"),
                },
            );
            assert_eq!(completed, 1);
            assert!(result
                .unwrap_err()
                .contains("2 条记录导入失败: missing token"));
        }
    }
}
