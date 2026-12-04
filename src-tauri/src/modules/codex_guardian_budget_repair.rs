use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::Value;
use sha2::{Digest, Sha256};
use toml_edit::{Document, Item, TableLike};
use uuid::Uuid;

use super::{atomic_write, config, i18n, logger, process, process_timeout};

const SYNC: &str = "sync_elastic_budgeting";
const ASYNC: &str = "async_elastic_budgeting";
const VALIDATION_TIMEOUT: Duration = Duration::from_secs(4);
const MISMATCH_PREFIX: &str = "elastic section minimums must sum to DEFAULT_MAX_INPUT_TOKENS (";

#[derive(Debug, PartialEq, Eq)]
enum Validation {
    Valid,
    BudgetMismatch,
    Other,
}

fn guardian(doc: &Document) -> Option<&dyn TableLike> {
    doc.get("features")?
        .as_table_like()?
        .get("guardianv2")?
        .as_table_like()
}

fn local_budget_switches(doc: &Document) -> impl Iterator<Item = &'static str> + '_ {
    [
        (SYNC, "sync_elastic_sections"),
        (ASYNC, "async_elastic_sections"),
    ]
    .into_iter()
    .filter(|(key, sections)| {
        guardian(doc).is_some_and(|table| {
            table.get(key).and_then(Item::as_bool) == Some(true)
                && table
                    .get(sections)
                    .and_then(Item::as_table_like)
                    .is_some_and(|t| !t.is_empty())
        })
    })
    .map(|(key, _)| key)
}

fn read_local_config(path: &Path) -> Option<(String, Document)> {
    // Atomic replacement acts on the directory entry. A symlink may point to
    // another instance or shared configuration and does not establish ownership.
    if !fs::symlink_metadata(path).ok()?.file_type().is_file() {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    let doc = text.parse::<Document>().ok()?;
    Some((text, doc))
}

pub(crate) fn has_local_elastic_budget(profile: &Path) -> bool {
    read_local_config(&profile.join("config.toml"))
        .is_some_and(|(_, doc)| local_budget_switches(&doc).next().is_some())
}

fn read_validation(success: bool, stdout: &[u8]) -> Validation {
    let Ok(response) = serde_json::from_slice::<Value>(stdout) else {
        return Validation::Other;
    };
    if success {
        return if response
            .get("appServerVersion")
            .and_then(Value::as_str)
            .is_some()
            && response
                .get("configRequirements")
                .is_some_and(Value::is_object)
        {
            Validation::Valid
        } else {
            Validation::Other
        };
    }
    let Some(data) = response.pointer("/error/data") else {
        return Validation::Other;
    };
    if data.get("reason").and_then(Value::as_str) == Some("configLoad")
        && data
            .get("detail")
            .and_then(Value::as_str)
            .is_some_and(|detail| {
                detail
                    .strip_prefix(MISMATCH_PREFIX)
                    .and_then(|values| values.split_once("), got "))
                    .is_some_and(|(required, actual)| {
                        matches!((required.parse::<u64>(), actual.parse::<u64>()),
                        (Ok(required), Ok(actual)) if required != actual)
                    })
            })
    {
        return Validation::BudgetMismatch;
    }
    Validation::Other
}

fn validate(
    executable: &Path,
    profile: &Path,
    cwd: &Path,
    launch_proxy: &process::CodexLaunchProxy,
    disabled: &[&str],
    deadline: Instant,
) -> Validation {
    let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
        return Validation::Other;
    };
    let mut command = Command::new(executable);
    command
        .args(["app-server", "--print-startup-config"])
        .env("CODEX_HOME", profile)
        .current_dir(cwd);
    process::apply_effective_proxy_env_to_command(&mut command, launch_proxy);
    for key in disabled {
        command
            .arg("-c")
            .arg(format!("features.guardianv2.{key}=false"));
    }
    match process_timeout::output_with_timeout(&mut command, remaining) {
        Ok(output) => read_validation(output.status.success(), &output.stdout),
        Err(error) => {
            logger::log_warn(&format!(
                "[Codex Guardian Budget] official validation unavailable: {error}"
            ));
            Validation::Other
        }
    }
}

fn thread_cwd(profile: &Path, thread: Uuid) -> Option<PathBuf> {
    for database in [
        profile.join("state_5.sqlite"),
        profile.join("sqlite/state_5.sqlite"),
    ] {
        let Ok(db) = rusqlite::Connection::open_with_flags(
            database,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        ) else {
            continue;
        };
        let _ = db.busy_timeout(Duration::ZERO);
        if let Ok(cwd) = db.query_row(
            "SELECT cwd FROM threads WHERE id = ?1",
            [thread.to_string()],
            |row| row.get::<_, String>(0),
        ) {
            let cwd = PathBuf::from(cwd);
            if cwd.is_absolute() && cwd.is_dir() {
                return Some(cwd);
            }
        }
    }
    None
}

/// The caller holds the existing profile mutation lease through validation and launch.
pub(crate) fn repair_before_launch(
    profile: &Path,
    thread: Option<Uuid>,
    launch_proxy: &process::CodexLaunchProxy,
    cancelled: impl Fn() -> bool,
) -> Result<bool, String> {
    let path = profile.join("config.toml");
    let Some((original, doc)) = read_local_config(&path) else {
        return Ok(false);
    };
    if local_budget_switches(&doc).next().is_none() {
        return Ok(false);
    }
    let Some(executable) = process::bundled_codex_app_server_path() else {
        return Ok(false);
    };
    let cwd = thread.and_then(|thread| thread_cwd(profile, thread));
    let deadline = Instant::now() + VALIDATION_TIMEOUT;
    let validate_profile = |disabled: &[&str]| {
        validate(
            &executable,
            profile,
            profile,
            launch_proxy,
            disabled,
            deadline,
        )
    };
    let validate_thread = || {
        cwd.as_deref().is_none_or(|cwd| {
            cwd == profile
                || validate(&executable, profile, cwd, launch_proxy, &[], deadline)
                    == Validation::Valid
        })
    };
    let result = repair(
        &path,
        &original,
        doc,
        validate_profile,
        validate_thread,
        cancelled,
    );
    result.map_err(|reason| {
        logger::log_warn(&format!(
            "[Codex Guardian Budget] recovery incomplete: path={}, reason={reason}",
            path.display()
        ));
        i18n::translate(
            &config::get_user_config().language,
            "codex.launchErrors.guardianBudgetRepairFailed",
            &[("path", &path.to_string_lossy())],
        )
    })
}

fn repair(
    path: &Path,
    original: &str,
    mut doc: Document,
    mut validate_profile: impl FnMut(&[&str]) -> Validation,
    validate_thread: impl FnOnce() -> bool,
    cancelled: impl Fn() -> bool,
) -> Result<bool, String> {
    if cancelled() || validate_profile(&[]) != Validation::BudgetMismatch {
        return Ok(false);
    }
    let switches: Vec<_> = local_budget_switches(&doc).collect();
    let mut candidates: Vec<&[&str]> = switches.chunks(1).collect();
    if switches.len() == 2 {
        candidates.push(&switches);
    }
    let mut selected = None;
    for candidate in candidates {
        if cancelled() {
            return Ok(false);
        }
        match validate_profile(candidate) {
            Validation::Valid => {
                selected = Some(candidate);
                break;
            }
            Validation::BudgetMismatch => {}
            Validation::Other => {
                return Err("official validation could not confirm a repair".into())
            }
        }
    }
    let Some(selected) = selected else {
        return Err("no local budget change passed validation".into());
    };
    if cancelled() {
        return Ok(false);
    }
    let guard = doc
        .get_mut("features")
        .and_then(Item::as_table_like_mut)
        .and_then(|features| features.get_mut("guardianv2"))
        .and_then(Item::as_table_like_mut)
        .expect("the selected switches belong to the local Guardian table");
    for key in selected {
        let value = guard
            .get_mut(key)
            .and_then(Item::as_value_mut)
            .expect("the selected switch is an existing boolean");
        let decor = value.decor().clone();
        *value = toml_edit::Value::from(false);
        *value.decor_mut() = decor;
    }
    let repaired = doc.to_string();
    if !atomic_write::write_string_atomic_if_hash_matches(
        path,
        Sha256::digest(original).into(),
        || Ok(repaired.clone()),
    )? {
        return Err("configuration was edited during validation".into());
    }
    // Validate the persisted profile without CLI overrides. A project or other
    // configuration layer may still reject it. Restore only our own write.
    if !cancelled()
        && validate_profile(&[]) == Validation::Valid
        && validate_thread()
        && !cancelled()
    {
        logger::log_info(&format!(
            "[Codex Guardian Budget] restored fixed budgeting: path={}, switches={}",
            path.display(),
            selected.join(",")
        ));
        return Ok(true);
    }
    if !atomic_write::restore_string_atomic_if_hash_matches(
        path,
        Sha256::digest(&repaired).into(),
        original,
    )? {
        return Err("configuration was edited during final validation".into());
    }
    if cancelled() {
        return Ok(false);
    }
    Err("persisted settings did not pass official validation".into())
}
