//! Restore references to local projects, SSH bookmarks and pins. Never copy
//! whole owner scopes, private thread lists or account IDs between accounts.
use super::{identity, sqlite_error, Connection, StateResult, Value};
use rusqlite::{OpenFlags, OptionalExtension};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

const SECTIONS: &str = "sidebar-custom-sections-v3";
const PINNED: &str = "unified-sidebar-pinned-order-v1";
const THREAD_ORDER: &str = "app-server-pinned-thread-order-v1";

fn saved_ssh_projects(state: &Value) -> BTreeSet<String> {
    let aliases: BTreeSet<_> = state[identity::CONNECTIONS]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|connection| {
            let host = connection["hostId"].as_str()?;
            let alias = connection["alias"].as_str()?.trim();
            (!alias.is_empty() && host.strip_prefix("remote-ssh-discovered:") == Some(alias))
                .then_some(host)
        })
        .collect();
    state["remote-projects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|project| {
            let id = project["id"].as_str()?;
            let host = project["hostId"].as_str()?;
            let path = project["remotePath"].as_str()?;
            (!id.trim().is_empty() && !path.trim().is_empty() && aliases.contains(host))
                .then(|| format!("codex:project:{id}"))
        })
        .collect()
}

fn atom(db: &Connection, scope: &str, key: &str) -> StateResult<Option<String>> {
    db.query_row(
        "SELECT value FROM settings WHERE scope=?1 AND key=?2",
        (scope, key),
        |r| r.get(0),
    )
    .optional()
    .map_err(sqlite_error)
}

// Migration receipts can include deliberately unpinned threads. Only the
// local app-server's live Pinned section determines membership and order.
fn local_pins(path: &Path) -> rusqlite::Result<Vec<String>> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_millis(150))?;
    let mut statement = db.prepare(
        "SELECT id FROM threads WHERE archived=0 AND thread_section_id=(
             SELECT min(id) FROM thread_sections WHERE name='Pinned' HAVING count(*)=1
         ) ORDER BY section_position, id",
    )?;
    let rows = statement.query_map([], |row| row.get(0))?;
    rows.collect()
}

pub(super) fn restore_pin_order(
    db: &Connection,
    profile: &Path,
    state: &Value,
    next: &str,
) -> StateResult<bool> {
    let Some(active) = identity::renderer_owner(state) else {
        return Ok(false);
    };
    if next == identity::SIGNED_OUT_OWNER || active == next {
        return Ok(false);
    }
    let scope = identity::scoped_owner_atoms_key(next);
    // An explicitly empty list is a saved choice. Only seed a new owner.
    if atom(db, &scope, PINNED)?.is_some() || atom(db, &scope, THREAD_ORDER)?.is_some() {
        return Ok(false);
    }
    let Some(path) = ["state_5.sqlite", "sqlite/state_5.sqlite"]
        .map(|p| profile.join(p))
        .into_iter()
        .find(|p| p.is_file())
    else {
        return Ok(false);
    };
    let Ok(mut ids) = local_pins(&path) else {
        return Ok(false);
    };
    ids.retain(|id| state["thread-project-membership-host-ids"][id] == "local");
    if ids.is_empty() {
        return Ok(false);
    }
    let unified = ids
        .iter()
        .map(|id| format!("codex:thread:local:{id}"))
        .collect::<Vec<_>>();
    for (key, list) in [(THREAD_ORDER, ids), (PINNED, unified)] {
        db.execute(
            "INSERT INTO settings (scope,key,value) VALUES (?1,?2,?3)
             ON CONFLICT(scope,key) DO UPDATE SET value=excluded.value",
            (&scope, key, serde_json::json!(list).to_string()),
        )
        .map_err(sqlite_error)?;
    }
    Ok(true)
}

// The nested key is the account ID, not the renderer hash. Only use shapes
// with exactly one bucket, and keep that bucket and its local section IDs.
fn sections(value: &mut Value) -> Option<&mut Vec<Value>> {
    let accounts = value.as_object_mut()?;
    if accounts.len() != 1 {
        return None;
    }
    accounts
        .values_mut()
        .next()?
        .get_mut("sections")?
        .as_array_mut()
}

fn local_id(section: &Value) -> Option<&str> {
    section["hostSectionIds"]["local"]
        .as_str()
        .filter(|id| !id.is_empty())
}

pub(super) fn restore_sections(
    db: &Connection,
    profile: &Path,
    state: &Value,
    next: &str,
) -> StateResult<bool> {
    let Some(active) = identity::renderer_owner(state) else {
        return Ok(false);
    };
    if next == identity::SIGNED_OUT_OWNER || active == next {
        return Ok(false);
    }
    let dest = identity::scoped_owner_atoms_key(next);
    let Some(raw) = atom(db, &dest, SECTIONS)? else {
        return Ok(false);
    };
    let Ok(mut target) = serde_json::from_str::<Value>(&raw) else {
        return Ok(false);
    };
    let Some(groups) = sections(&mut target) else {
        return Ok(false);
    };
    // Like project order, local membership follows the outgoing renderer.
    // After sign-out there is no current local layout to import.
    let local = if active == identity::SIGNED_OUT_OWNER {
        Default::default()
    } else {
        crate::modules::codex_session_visibility::local_section_project_ids(profile, state)
    };
    let ssh = saved_ssh_projects(state);
    if local.is_empty() && ssh.is_empty() {
        return Ok(false);
    }
    let is_local = |key: &str| {
        key.strip_prefix(PROJECT_PREFIX)
            .is_some_and(|id| local.contains(id))
    };
    let mut assigned = BTreeSet::new();
    let mut available = BTreeSet::new();
    for group in groups.iter() {
        let Some(items) = group["itemKeys"].as_array() else {
            return Ok(false);
        };
        if let Some(id) = local_id(group) {
            if !available.insert(id) {
                return Ok(false);
            }
        }
        assigned.extend(items.iter().filter_map(Value::as_str).map(str::to_owned));
    }
    if available.is_empty() {
        return Ok(false);
    }
    if let Some(pins) = atom(db, &dest, PINNED)? {
        let Ok(keys) = serde_json::from_str::<Vec<String>>(&pins) else {
            return Ok(false);
        };
        assigned.extend(keys);
    }
    assigned.extend(
        state["pinned-project-ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|id| format!("codex:project:{id}")),
    );

    // With a known renderer, only its layout can donate. After sign-out,
    // exclude projects whose native group differs across saved layouts.
    let mut stmt = db
        .prepare(
            "SELECT value FROM settings WHERE key=?1 AND scope GLOB 'electron-owner-atoms:*'
             AND scope<>?2 AND scope<>?3 AND (?4 OR scope=?5) ORDER BY scope",
        )
        .map_err(sqlite_error)?;
    let mut rows = stmt
        .query((
            SECTIONS,
            &dest,
            identity::scoped_owner_atoms_key(identity::SIGNED_OUT_OWNER),
            active == identity::SIGNED_OUT_OWNER,
            identity::scoped_owner_atoms_key(active),
        ))
        .map_err(sqlite_error)?;
    let mut placements = BTreeMap::new();
    let mut orders: BTreeMap<String, Vec<String>> = BTreeMap::new();
    while let Some(row) = rows.next().map_err(sqlite_error)? {
        let source: String = row.get(0).map_err(sqlite_error)?;
        let Ok(mut donor) = serde_json::from_str::<Value>(&source) else {
            continue;
        };
        let Some(donor_groups) = sections(&mut donor) else {
            continue;
        };
        for group in donor_groups {
            let Some(id) = local_id(group) else { continue };
            let mut keys = Vec::new();
            for key in group["itemKeys"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if assigned.contains(key) || (!is_local(key) && !ssh.contains(key)) {
                    continue;
                }
                let previous = placements
                    .entry(key.to_owned())
                    .or_insert_with(|| id.to_owned());
                if previous != id {
                    assigned.insert(key.to_owned());
                }
                if !keys.iter().any(|k| k == key) {
                    keys.push(key.to_owned());
                }
            }
            if available.contains(id) {
                // Retain the most complete order and append missing projects
                // from smaller layouts without disturbing their relative order.
                let order = orders.entry(id.to_owned()).or_default();
                if keys.len() > order.len() {
                    std::mem::swap(order, &mut keys);
                }
                for key in keys {
                    if !order.contains(&key) {
                        order.push(key);
                    }
                }
            }
        }
    }
    let mut changed = false;
    for group in groups {
        let Some(keys) = local_id(group).and_then(|id| orders.remove(id)) else {
            continue;
        };
        let Some(items) = group["itemKeys"].as_array_mut() else {
            continue;
        };
        // SSH restoration remains empty-only. Append local additions without
        // reordering the destination or moving a project from another section.
        let before = items.len();
        items.extend(
            keys.into_iter()
                .filter(|key| !assigned.contains(key) && (before == 0 || is_local(key)))
                .map(Value::String),
        );
        changed |= items.len() != before;
    }
    if changed {
        db.execute(
            "UPDATE settings SET value=?1 WHERE scope=?2 AND key=?3",
            (target.to_string(), dest, SECTIONS),
        )
        .map_err(sqlite_error)?;
    }
    Ok(changed)
}

const PROJECT_ORDER: &str = "unified-sidebar-project-order-v1";
const PROJECT_PREFIX: &str = "codex:project:";
const EXPANDED: &str = "sidebar-project-expanded-v1-codex:";
const LIST_EXPANDED: &str = "sidebar-project-list-expanded-v1";

fn project_layout(db: &Connection, scope: &str) -> StateResult<BTreeMap<String, String>> {
    let mut query = db
        .prepare(
            "SELECT key,value FROM settings WHERE scope=?1 AND
         (key IN (?2,?3) OR key GLOB 'sidebar-project-expanded-v1-codex:*')",
        )
        .map_err(sqlite_error)?;
    let rows = query
        .query_map((scope, PROJECT_ORDER, LIST_EXPANDED), |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .map_err(sqlite_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sqlite_error)
}

pub(super) fn sync_local_layout(db: &Connection, state: &Value, next: &str) -> StateResult<bool> {
    let (Some(active), Some(local)) = (
        identity::renderer_owner(state),
        state["local-projects"].as_object(),
    ) else {
        return Ok(false);
    };
    if active == next
        || active == identity::SIGNED_OUT_OWNER
        || next == identity::SIGNED_OUT_OWNER
        || local.is_empty()
    {
        return Ok(false);
    }
    let dest = identity::scoped_owner_atoms_key(next);
    let source = project_layout(db, &identity::scoped_owner_atoms_key(active))?;
    let target = project_layout(db, &dest)?;
    let mut changed = false;
    let mut write = db
        .prepare(
            "INSERT INTO settings(scope,key,value) VALUES (?1,?2,?3)
         ON CONFLICT(scope,key) DO UPDATE SET value=excluded.value",
        )
        .map_err(sqlite_error)?;
    let order = |layout: &BTreeMap<String, String>| match layout.get(PROJECT_ORDER) {
        Some(raw) => serde_json::from_str::<Vec<String>>(raw).ok(),
        None => Some(Vec::new()),
    };
    if let (Some(from), Some(to)) = (order(&source), order(&target)) {
        let is_local = |item: &str| {
            item.strip_prefix(PROJECT_PREFIX)
                .is_some_and(|id| local.contains_key(id))
        };
        // Desktop appends projects absent from the owner's saved order.
        let fallback = state["project-order"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|id| format!("{PROJECT_PREFIX}{id}"));
        let mut seen = BTreeSet::new();
        let mut items = from
            .into_iter()
            .chain(fallback)
            .chain(to.iter().cloned())
            .filter(|item| is_local(item) && seen.insert(item.clone()));
        // Only replace local slots. Never import another owner's private entries.
        let mut merged = Vec::new();
        for item in &to {
            if !is_local(item) {
                merged.push(item.clone());
            } else if let Some(value) = items.next() {
                merged.push(value);
            }
        }
        merged.extend(items);
        if merged != to {
            write
                .execute((&dest, PROJECT_ORDER, serde_json::json!(merged).to_string()))
                .map_err(sqlite_error)?;
            changed = true;
        }
    }
    let keys = local
        .keys()
        .map(|id| format!("{EXPANDED}{id}"))
        .chain(std::iter::once(LIST_EXPANDED.to_owned()));
    for key in keys {
        if source.get(&key) == target.get(&key) {
            continue;
        }
        match source.get(&key).map(String::as_str) {
            Some(value @ ("true" | "false" | "null")) => {
                write.execute((&dest, &key, value)).map_err(sqlite_error)?;
            }
            None => {
                // Missing means the native default, not the destination's last choice.
                db.execute(
                    "DELETE FROM settings WHERE scope=?1 AND key=?2",
                    (&dest, &key),
                )
                .map_err(sqlite_error)?;
            }
            _ => continue,
        }
        changed = true;
    }
    Ok(changed)
}
