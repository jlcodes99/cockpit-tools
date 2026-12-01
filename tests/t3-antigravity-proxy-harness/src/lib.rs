//! Isolated integration harness: production projector and orchestration are
//! included by path. Storage/control/resolver/process boundaries are mocks.
//! Mock sealing checks opacity/call flow, NOT production AES correctness.
#![allow(dead_code)]
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug)]
enum Event {
    Resolve(String),
    Pairs,
    Seal,
    Open,
    Connect(String),
    WaitStart(String),
    WaitDone(String),
    Reload(String, Value),
    Metadata(String),
    Offline(String),
    Invalidate(String),
    Warning,
}
#[derive(Default)]
struct Mocks {
    default_dir: PathBuf,
    instances: Vec<modules::t3code_provider_bindings::t3code_instance::Instance>,
    managed: HashSet<String>,
    resolver_fails: bool,
    listener_fails: bool,
    endpoint: HashMap<String, String>,
    running: HashSet<String>,
    connect_fails: bool,
    wait_fails: bool,
    reload_failures: usize,
    metadata_failures: usize,
    metadata_calls: usize,
    metadata_fail_at: Option<usize>,
    listener_fail_routes: HashSet<String>,
    seal_fails: bool,
    sealed: HashMap<String, Value>,
    seal_count: usize,
    events: Vec<Event>,
}
fn mocks() -> &'static Mutex<Mocks> {
    static MOCKS: OnceLock<Mutex<Mocks>> = OnceLock::new();
    MOCKS.get_or_init(Default::default)
}
fn access<T>(f: impl FnOnce(&mut Mocks) -> T) -> T {
    f(&mut mocks().lock().unwrap_or_else(|e| e.into_inner()))
}
fn event(event: Event) {
    access(|m| m.events.push(event));
}

mod modules;
