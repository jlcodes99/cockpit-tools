//! Restore references to existing SSH bookmarks and local pins. Never copy
//! whole owner scopes, private thread lists or account IDs between accounts.
use super::{identity, sqlite_error, Connection, Map, StateResult, Value};
use rusqlite::{OpenFlags, OptionalExtension};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

const SECTIONS: &str = "sidebar-custom-sections-v3";
const PINNED: &str = "unified-sidebar-pinned-order-v1";
const THREAD_ORDER: &str = "app-server-pinned-thread-order-v1";
type Projects = BTreeMap<String, String>;

pub(super) fn saved_projects(state: &Value) -> Projects {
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
                .then(|| (format!("codex:project:{id}"), host.to_owned()))
        })
        .collect()
}

// There is no authoritative "previous account" after a native sign-out.
// Never replace an existing destination preference map (including an empty
// one), or enable a host for which any saved preference disagrees.
pub(super) fn restore_switches(state: &mut Value, next: &str, projects: &Projects) -> bool {
    let key = identity::scoped_auto_connect_key(next);
    if next == identity::SIGNED_OUT_OWNER || state.get(&key).is_some() {
        return false;
    }
    // A preference explicitly recorded while signed out takes precedence.
    let signed_out_key = identity::scoped_auto_connect_key(identity::SIGNED_OUT_OWNER);
    if state.get(&signed_out_key).is_some() {
        return identity::inherit_scoped_auto_connect(state, next);
    }
    if projects.is_empty() {
        return false;
    }
    let prefix = identity::scoped_auto_connect_key("");
    let Some(settings) = state.as_object() else {
        return false;
    };
    let sources = settings
        .iter()
        .filter_map(|(key, value)| {
            let owner = key.strip_prefix(&prefix)?;
            (!owner.is_empty() && owner != identity::SIGNED_OUT_OWNER).then_some(value)
        })
        .collect::<Vec<_>>();
    if sources.iter().any(|value| !value.is_object()) {
        return false;
    }
    let mut prefs = Map::new();
    for host in projects.values().collect::<BTreeSet<_>>() {
        let mut values = sources.iter().filter_map(|source| source.get(host));
        if let Some(first) = values.next() {
            if first.is_boolean() && values.all(|value| value == first) {
                prefs.insert(host.clone(), first.clone());
            }
        }
    }
    if prefs.is_empty() {
        return false;
    }
    state[key] = Value::Object(prefs);
    true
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
    for key in [PINNED, THREAD_ORDER] {
        if let Some(raw) = atom(db, &scope, key)? {
            if !matches!(serde_json::from_str::<Vec<String>>(&raw), Ok(v) if v.is_empty()) {
                return Ok(false);
            }
        }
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
    state: &Value,
    next: &str,
    projects: &Projects,
) -> StateResult<bool> {
    let Some(active) = identity::renderer_owner(state) else {
        return Ok(false);
    };
    if next == identity::SIGNED_OUT_OWNER || active == next || projects.is_empty() {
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
    let mut assigned = BTreeSet::new();
    let mut available = BTreeSet::new();
    for group in groups.iter() {
        let Some(items) = group["itemKeys"].as_array() else {
            return Ok(false);
        };
        if items.is_empty() {
            if let Some(id) = local_id(group) {
                if !available.insert(id) {
                    return Ok(false);
                }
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
                if !projects.contains_key(key) || assigned.contains(key) {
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
        if !group["itemKeys"].as_array().is_some_and(Vec::is_empty) {
            continue;
        }
        let Some(keys) = local_id(group).and_then(|id| orders.remove(id)) else {
            continue;
        };
        let items: Vec<_> = keys
            .into_iter()
            .filter(|key| !assigned.contains(key))
            .map(Value::String)
            .collect();
        if !items.is_empty() {
            group["itemKeys"] = Value::Array(items);
            changed = true;
        }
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
