//! 跨版本保留的用户界面记忆（已关闭引导、不再提示等）。
//! 存在数据目录，不依赖 WebView localStorage。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::modules::account;
use crate::modules::atomic_write::write_string_atomic;

const USER_MEMORY_FILE: &str = "user_memory.json";

static MEMORY_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UserMemory {
    #[serde(default)]
    pub dismissed: BTreeMap<String, bool>,
    #[serde(default)]
    pub lists: BTreeMap<String, Vec<String>>,
}

fn memory_path() -> Result<PathBuf, String> {
    Ok(account::get_data_dir()?.join(USER_MEMORY_FILE))
}

fn read_memory_from_path(path: &PathBuf) -> Result<UserMemory, String> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(UserMemory::default()),
        Err(error) => return Err(format!("读取用户记忆失败: {error}")),
    };
    serde_json::from_str(&raw).map_err(|error| format!("用户记忆格式无效，已保留原文件: {error}"))
}

fn write_memory_to_path(path: &PathBuf, memory: &UserMemory) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(memory)
        .map_err(|error| format!("序列化用户记忆失败: {error}"))?;
    write_string_atomic(path, &raw)
}

fn mutate_memory(edit: impl FnOnce(&mut UserMemory) -> bool) -> Result<UserMemory, String> {
    let _guard = MEMORY_LOCK
        .lock()
        .map_err(|_| "用户记忆锁已损坏".to_string())?;
    let path = memory_path()?;
    let mut memory = read_memory_from_path(&path)?;
    if edit(&mut memory) {
        write_memory_to_path(&path, &memory)?;
    }
    Ok(memory)
}

pub fn load_user_memory(legacy: Option<UserMemory>) -> Result<UserMemory, String> {
    mutate_memory(|memory| legacy.is_some_and(|legacy| migrate_missing(memory, legacy)))
}

fn migrate_missing(memory: &mut UserMemory, legacy: UserMemory) -> bool {
    let mut changed = false;
    for (id, dismissed) in legacy.dismissed {
        if dismissed && !id.trim().is_empty() && !memory.dismissed.contains_key(&id) {
            memory.dismissed.insert(id, true);
            changed = true;
        }
    }
    for (id, items) in legacy.lists {
        if !id.trim().is_empty() && !memory.lists.contains_key(&id) && !items.is_empty() {
            changed |= apply_memory_list(memory, &id, items);
        }
    }
    changed
}

pub fn mark_user_memory_dismissed(id: &str) -> Result<UserMemory, String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("记忆项不能为空".to_string());
    }
    mutate_memory(|memory| memory.dismissed.insert(id.to_string(), true) != Some(true))
}

fn sanitize_memory_list(items: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut next = Vec::new();
    for item in items {
        let id = item.trim().to_string();
        if id.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        next.push(id);
    }
    next
}

fn apply_memory_list(memory: &mut UserMemory, id: &str, items: Vec<String>) -> bool {
    let next = sanitize_memory_list(items);
    let existing_empty = memory
        .lists
        .get(id)
        .map(|value| value.is_empty())
        .unwrap_or(true);
    // 账号列表尚未就绪时前端可能写出空数组，禁止用空列表覆盖已有排序。
    if next.is_empty() && !existing_empty {
        return false;
    }
    if memory.lists.get(id) == Some(&next) {
        return false;
    }
    memory.lists.insert(id.to_string(), next);
    true
}

pub fn save_user_memory_list(id: &str, items: Vec<String>) -> Result<UserMemory, String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("记忆项不能为空".to_string());
    }
    mutate_memory(|memory| apply_memory_list(memory, id, items))
}
