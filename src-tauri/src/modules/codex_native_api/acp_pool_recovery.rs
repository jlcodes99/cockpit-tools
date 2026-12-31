// The verified local instance or API caller plus original client thread own the
// checkpoint. Only completed native sessions move. RPCs stay with their process.
use super::*;

pub(super) fn rejected(error: &ServiceError) -> bool {
    matches!(
        error.code,
        "antigravity_resource_exhausted"
            | "acp_member_rate_limited"
            | "acp_authentication_failed"
            | "antigravity_acp_authentication_required"
    )
}

// A shared service and profile-specific listener can be alive together.
// Serialize turns for one verified Codex home/thread across those listeners.
// Only weak references survive a request, and closing an actor unregisters it.
type Key = (String, String);
#[derive(Default)]
struct LocalTurn {
    gate: Weak<TurnGate>,
    actor: Weak<Entry>,
}
static LOCAL: std::sync::LazyLock<Mutex<HashMap<Key, LocalTurn>>> =
    std::sync::LazyLock::new(Default::default);

pub(super) fn attached(owner: &Owner) -> Option<Arc<Entry>> {
    let key = (owner.caller_id.clone(), owner.thread_id.clone());
    LOCAL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)?
        .actor
        .upgrade()
}

pub(super) fn attach(entry: &Arc<Entry>) {
    let key = (entry.owner.caller_id.clone(), entry.owner.thread_id.clone());
    if let Some(turn) = LOCAL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_mut(&key)
    {
        turn.actor = Arc::downgrade(entry);
    }
}

pub(super) fn detach(entry: &Entry) {
    let key = (entry.owner.caller_id.clone(), entry.owner.thread_id.clone());
    let mut local = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(turn) = local.get_mut(&key) {
        if std::ptr::eq(turn.actor.as_ptr(), entry) {
            turn.actor = Weak::new();
            if turn.gate.strong_count() == 0 {
                local.remove(&key);
            }
        }
    }
}

// A turn owns the native session until its result is delivered or dropped.
// Keep the last reply only while identical concurrent callers are queued.
pub(super) type TurnGate = AsyncMutex<Option<(String, Value)>>;
pub(in super::super) struct TurnGuard {
    registry: Arc<Registry>,
    key: Key,
    local: bool,
    lock: tokio::sync::OwnedMutexGuard<Option<(String, Value)>>,
    pub(in super::super) waited: bool,
}

impl TurnGuard {
    fn fingerprint(&self, config: &LaunchConfig, body: &Value, compact: bool) -> String {
        let mut hash = Sha256::new();
        hash.update(config.credential_revision());
        serde_json::to_writer(&mut hash, &(
            Arc::as_ptr(&self.registry) as usize, &config.account_id, &config.source_generation,
            &config.turn_id, &config.model, &config.effort, compact, config.inline_summary, body,
        )).expect("valid JSON request");
        format!("{:x}", hash.finalize())
    }

    pub(super) fn duplicate(&mut self, config: &LaunchConfig, body: &Value, compact: bool) -> Option<Value> {
        let (key, value) = self.lock.as_ref()?;
        if *key == self.fingerprint(config, body, compact) {
            return Some(value.clone());
        }
        *self.lock = None;
        None
    }

    pub(super) fn remember(&mut self, config: &LaunchConfig, body: &Value, compact: bool, reply: &Value) {
        if Arc::strong_count(tokio::sync::OwnedMutexGuard::mutex(&self.lock)) > 1 {
            *self.lock = Some((self.fingerprint(config, body, compact), reply.clone()));
        }
    }
}

impl Drop for TurnGuard {
    fn drop(&mut self) {
        if self.local {
            let mut local = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
            if local.get(&self.key).is_some_and(|t| t.gate.strong_count() == 1 && t.actor.strong_count() == 0) {
                local.remove(&self.key);
            }
        } else {
            let mut index = self.registry.index.lock().unwrap_or_else(|e| e.into_inner());
            if index.pool_turns.get(&self.key).is_some_and(|gate| gate.strong_count() == 1) {
                index.pool_turns.remove(&self.key);
            }
        }
    }
}

fn gate(slot: &mut Weak<TurnGate>) -> Arc<TurnGate> {
    slot.upgrade().unwrap_or_else(|| {
        let gate = Arc::new(AsyncMutex::new(None));
        *slot = Arc::downgrade(&gate);
        gate
    })
}

pub(super) fn preferred(account: &str, cursors: &[Cursor], ag: bool) -> Option<String> {
    let prefix = if ag {
        "antigravity-oauth:"
    } else {
        "workbuddy-oauth:"
    };
    std::iter::once(account)
        .chain(cursors.iter().rev().map(|c| c.account_id.as_str()))
        .find(|id| id.starts_with(prefix))
        .map(str::to_owned)
}

impl Registry {
    fn root(&self, ag: bool, local: Option<&LocalProfile>) -> PathBuf {
        if let Some(profile) = local {
            return profile.sessions_root(ag);
        }
        if ag {
            self.antigravity_sessions.clone()
        } else {
            self.workbuddy_sessions.clone()
        }
    }

    // The stock and CLI builds share an identity store but have distinct
    // session roots. Probe only for ownership; never import the other login's
    // history, even when the client supplies a whole transcript after restart.
    fn other_workbuddy_root(root: &Path) -> Option<PathBuf> {
        let other = match root.extension()?.to_str()? {
            "workbuddy-cli-sessions" => "workbuddy-sessions",
            "workbuddy-sessions" => "workbuddy-cli-sessions",
            _ => return None,
        };
        Some(root.with_extension(other))
    }

    // Retain the first platform's directory and per-account subdirectories.
    // Also find checkpoints created by versions which only looked in one root.
    pub(super) async fn locate(
        &self,
        owner: &Owner,
        root: &Path,
        alternate: &Path,
    ) -> Result<SessionFiles, ServiceError> {
        let files = |path: &Path| SessionFiles::new(path, &owner.caller_id, &owner.thread_id);
        let current = files(root);
        let other = files(alternate);
        if !tokio::fs::try_exists(current.dir.join("checkpoint.json"))
            .await
            .map_err(|_| antigravity_session::storage_error())?
            && tokio::fs::try_exists(other.dir.join("checkpoint.json"))
                .await
                .map_err(|_| antigravity_session::storage_error())?
        {
            return Ok(other);
        }
        Ok(current)
    }

    pub(super) async fn files_for(
        &self,
        owner: &Owner,
        ag: bool,
        local: Option<&LocalProfile>,
    ) -> Result<SessionFiles, ServiceError> {
        if let Some(files) = owner_entry(
            &*self.index.lock().unwrap_or_else(|e| e.into_inner()),
            owner,
        )
        .and_then(|entry| entry.session_files.clone())
        {
            return Ok(files);
        }
        let root = self.root(ag, local);
        if let Some(other) = Self::other_workbuddy_root(&root) {
            let foreign = SessionFiles::new(&other, &owner.caller_id, &owner.thread_id);
            reject_other_login(foreign.dir.join("checkpoint.json")).await?;
        }
        self.locate(owner, &root, &self.root(!ag, local)).await
    }

    pub(in super::super) async fn start_pool_turn(
        self: &Arc<Self>, owner: &Owner, local: bool, mut stop: StopSignal,
    ) -> Result<TurnGuard, ServiceError> {
        let key = (owner.caller_id.clone(), owner.thread_id.clone());
        let queue = if local {
            let mut turns = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
            gate(&mut turns.entry(key.clone()).or_default().gate)
        } else {
            let mut index = self.index.lock().unwrap_or_else(|e| e.into_inner());
            gate(index.pool_turns.entry(key.clone()).or_default())
        };
        let (lock, waited) = match queue.clone().try_lock_owned() {
            Ok(lock) => (lock, false),
            Err(_) => {
                let lock = tokio::select! {
                    _ = stop.wait() => return Err(super::super::lifecycle::stopping_error()),
                    acquired = tokio::time::timeout(TURN_QUEUE_TIMEOUT, queue.lock_owned()) => acquired
                        .map_err(|_| error(504, "acp_turn_queue_timeout", "Timed out waiting for the current conversation turn"))?,
                };
                (lock, true)
            }
        };
        Ok(TurnGuard { registry: self.clone(), key, local, lock, waited })
    }

    pub(in super::super) async fn pool_continuation(
        &self,
        caller: &str,
        body: &Value,
        thread: Option<&str>,
        antigravity: bool,
        local: Option<&LocalProfile>,
    ) -> Result<Option<Continuation>, ServiceError> {
        if let Some(thread) = thread {
            let owner = Owner {
                caller_id: caller.into(),
                thread_id: thread.into(),
            };
            let current = self.continuation_for_owner(&owner, body, antigravity, local).await?;
            if current.is_some() {
                return Ok(current);
            }
        } else if let Some(response) = body["previous_response_id"].as_str() {
            for platform in [antigravity, !antigravity] {
                let path =
                    SessionFiles::response_path(&self.root(platform, local), caller, response);
                match tokio::fs::read_to_string(path).await {
                    Ok(thread_id) => {
                        let owner = Owner {
                            caller_id: caller.into(),
                            thread_id,
                        };
                        let current = self.continuation_for_owner(&owner, body, antigravity, local).await?;
                        if current.is_none() && !protocol::standalone_question(body) {
                            return Err(expired());
                        }
                        return Ok(current);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                    Err(_) => return Err(antigravity_session::storage_error()),
                }
            }
        }
        // Only a miss needs a second login lookup. A caller may supply just
        // the old response ID, or resend it with a newly assigned thread.
        if let Some(response) = body["previous_response_id"].as_str()
            .filter(|id| !antigravity && id.starts_with("resp_wb_"))
        {
            if let Some(other) = Self::other_workbuddy_root(&self.root(false, local)) {
                reject_other_login(SessionFiles::response_path(&other, caller, response)).await?;
            }
        }
        if thread.is_some() {
            return Ok(None);
        }
        let index = self.index.lock().unwrap_or_else(|e| e.into_inner());
        let found = match lookup(&index, caller, body, None) {
            Err(error) if error.code == "workbuddy_conversation_expired" && protocol::standalone_question(body) => None,
            result => result?,
        };
        let Some(entry) = found else {
            return Ok(None);
        };
        Ok(Some(Continuation {
            preferred: preferred(&entry.source.account_id, &entry.cursors, antigravity),
            account_id: entry.source.account_id.clone(),
            source_generation: entry.source.source_generation.clone(),
            thread_id: entry.owner.thread_id.clone(),
        }))
    }

    pub(super) async fn reject_attempt(
        &self,
        entry: &Entry,
        saved: Option<Checkpoint>,
    ) -> Result<(), ServiceError> {
        entry.cancel.send_replace(true);
        if let Some(Ok(actor)) = entry.actor.get() {
            if !actor.wait_cleanup().await {
                return Err(expired());
            }
        }
        let files = entry.session_files.as_ref().ok_or_else(expired)?;
        if let Some(saved) = saved {
            files.write(saved).await?;
        } else {
            files.clear_rejected_start().await?;
        }
        let mut index = self.index.lock().unwrap_or_else(|e| e.into_inner());
        if owner_entry(&index, &entry.owner).is_some_and(|live| live.id == entry.id) {
            index
                .threads
                .remove(&(entry.owner.caller_id.clone(), entry.owner.thread_id.clone()));
            index.entries.remove(&entry.id);
            index.responses.retain(|_, id| *id != entry.id);
            index.messages.retain(|_, id| *id != entry.id);
            index.calls.retain(|_, id| *id != entry.id);
        }
        Ok(())
    }
}

async fn reject_other_login(path: PathBuf) -> Result<(), ServiceError> {
    if tokio::fs::try_exists(path).await.map_err(|_| antigravity_session::storage_error())? {
        return Err(workbuddy_cli::source_changed());
    }
    Ok(())
}

// A verified local profile may have an expired or unreadable rollout. Never
// import unverified records. An in-memory snapshot can still be available.
pub(super) async fn local_history(
    profile: &LocalProfile,
    thread: &str,
    body: &Value,
) -> Result<Option<Vec<Value>>, ServiceError> {
    match profile.read(thread, body).await {
        Err(error) if error.code == "acp_local_history_unavailable" => {
            crate::modules::logger::log_warn("ACP could not verify local history, skipping the unavailable rollout");
            Ok(None)
        }
        result => result,
    }
}

pub(super) async fn open_history(
    files: &SessionFiles,
    state: &Checkpoint,
) -> Result<Vec<Value>, ServiceError> {
    let Some(blob) = &state.pool_history else {
        return Ok(Vec::new());
    };
    acp_recovery::expand(
        files.clone(),
        state.account_id.clone(),
        vec![json!({"type":"compaction","encrypted_content":blob})],
    )
    .await
}

pub(super) struct Transfer {
    pub history: Vec<Value>,
    pub hashes: Vec<Value>,
    pub delta: Vec<Value>,
}

pub(super) fn profile_id(config: &LaunchConfig) -> &str {
    config
        .antigravity_source
        .as_ref()
        .map(|a| a.id.as_str())
        .unwrap_or(&config.account_id)
}

// Match the exact prefix which the destination has already seen. A rewritten
// branch or a different compaction boundary must never load an old session.
fn prefix(hashes: &[Value]) -> String {
    let mut hash = Sha256::new();
    for item in hashes {
        hash.update(item.as_str().unwrap_or_default().as_bytes());
    }
    format!("{:x}", hash.finalize())
}

pub(super) fn cursors(
    state: Option<&Checkpoint>,
    config: &LaunchConfig,
    transfer: Option<&Transfer>,
) -> (Vec<Cursor>, Option<Cursor>) {
    let Some(state) = state else {
        return (vec![], None);
    };
    let mut cursors = state.cursors.clone();
    let ag = config.antigravity_source.is_some();
    let same_platform = |account: &str| account.starts_with(if ag {
        "antigravity-oauth:"
    } else {
        "workbuddy-oauth:"
    });
    let target = cursors.iter().rev().find(|c| same_platform(&c.account_id))
        .filter(|c| c.account_id != config.account_id || c.source_generation == config.source_generation)
        .cloned();
    cursors.retain(|c| !same_platform(&c.account_id) && c.account_id != state.account_id);
    let Some(data) = transfer else {
        return (cursors, None);
    };
    if same_platform(&state.account_id) && state.incomplete {
        return (cursors, None);
    }
    if !state.incomplete
        && state.account_id != config.account_id
        && !state.history.is_empty()
        && data.hashes.starts_with(&state.history)
    {
        let last = Cursor {
            workspace_owner: state.workspace_owner.clone(),
            account_id: state.account_id.clone(),
            source_generation: state.source_generation.clone(),
            session_id: state.session_id.clone(),
            count: state.history.len(),
            prefix: prefix(&state.history),
        };
        if same_platform(&state.account_id) {
            // The outgoing account owns the newest completed native state.
            // An older copy on a returning account would miss intervening turns.
            return (cursors, Some(last));
        }
        cursors.retain(|c| !c.account_id.starts_with(if ag { "workbuddy-oauth:" } else { "antigravity-oauth:" }));
        cursors.push(last);
    }
    let target = target.filter(|c| {
        c.count > 0
        && data.hashes.get(..c.count).is_some_and(|p| prefix(p) == c.prefix)
        // Expanded capsules and bounded tails can change positions. Only
        // skip items when their content matches, even with a matching ID.
        && data.history.get(..c.count).is_some_and(|p| p.iter().map(|v| history_item(&semantic(v)))
            .eq(data.hashes.iter().take(c.count).cloned()))
    });
    (cursors, target)
}

pub(super) fn matches_local_tail(saved: &[Value], expected: &[Value], active: Option<&ActiveTurn>) -> bool {
    // A delayed or rolled-back JSONL tail is not proof of the
    // latest acknowledged response. Match the semantic tail.
    let last = saved
        .iter()
        .rev()
        .find(|v| !display_only(v) && v["phase"] != "commentary");
    // Replies can be identical ("OK") on two branches. Verify
    // the preceding user message too when its digest is available.
    let user_matches = active.is_none_or(|turn| {
        saved
            .iter()
            .rev()
            .find(|v| v["role"] == "user")
            .is_some_and(|v| digest(&semantic(v)) == turn.user_digest)
    });
    user_matches && last.is_some_and(|v| expected.last() == Some(&history_item(&semantic(v))))
}

// A short "continue" may arrive without a transcript. Prefer the actor
// that produced the checkpoint, then the verified rollout or pool capsule.
pub(super) async fn stored_history(
    files: &SessionFiles,
    state: &Checkpoint,
    expected: &[Value],
    body: &Value,
    local: Option<&LocalProfile>,
    thread: &str,
    live: Option<&Entry>,
) -> Result<Vec<Value>, ServiceError> {
    let owner = state.capsule_owner.as_ref().unwrap_or(&state.account_id);
    if let Some(profile) = local {
        let snapshot = live
            .filter(|e| e.source.account_id == state.account_id && e.source.source_generation == state.source_generation)
            .and_then(|e| e.actor.get()?.as_ref().ok())
            .and_then(|actor| {
                let core = actor.core.lock().unwrap_or_else(|e| e.into_inner());
                (core.latest_response.is_some() && core.latest_response == state.latest_response
                    && core.history == expected).then(|| core.transcript.snapshot())
            }).unwrap_or_default();
        // A restarted actor may have every hash but only the new messages.
        // Prefer the verified rollout to that partial in-memory tail.
        if snapshot.is_empty() || snapshot.len() < expected.len() {
            if let Some(mut saved) = local_history(profile, thread, body).await? {
                if matches_local_tail(&saved, expected, state.active_turn.as_ref()) {
                    saved.retain(|v| !display_only(v));
                    return acp_recovery::expand(files.clone(), owner.clone(), saved).await;
                }
            }
        }
        if !snapshot.is_empty() {
            let items = snapshot.into_iter().map(Arc::unwrap_or_clone).collect();
            return acp_recovery::expand(files.clone(), owner.clone(), items).await;
        }
    }
    open_history(files, state).await
}

pub(super) async fn handoff(
    files: &SessionFiles,
    state: &Checkpoint,
    body: &Value,
    items: &[Value],
    resume: Option<&ToolResume>,
    local: Option<&LocalProfile>,
    thread: &str,
    live: Option<&Entry>,
) -> Result<Transfer, ServiceError> {
    if body["previous_response_id"]
        .as_str()
        .is_some_and(|id| Some(id) != state.latest_response.as_deref())
        && !protocol::standalone_question(body)
    {
        return Err(conflict());
    }
    let canonical: Vec<_> = items
        .iter()
        .filter(|item| !display_only(item))
        .map(semantic)
        .collect();
    let n = resume.map_or(state.history.len(), |step| step.history_len);
    let expected = state.history.get(..n).ok_or_else(conflict)?;
    let fresh = protocol::fresh_user_turn(items);
    let delta = history_delta(
        expected,
        &canonical,
        body["previous_response_id"].is_string()
            || (local.is_some() && fresh && protocol::recovery_turn(items).is_none()),
    )?;
    if resume.is_none() && !protocol::fresh_user_turn(&delta) {
        return Err(conflict());
    }
    let end = canonical.len() - delta.len();
    let capsule_owner = state.capsule_owner.as_ref().unwrap_or(&state.account_id);
    let expand = |v| acp_recovery::expand(files.clone(), capsule_owner.clone(), v);
    let history = if end >= n && n > 0 {
        // A complete client request always wins over an older stored copy.
        let previous: Vec<_> = items
            .iter()
            .filter(|item| !display_only(item))
            .skip(end - n)
            .take(n)
            .cloned()
            .collect();
        expand(previous).await?
    } else {
        stored_history(files, state, expected, body, local, thread, live).await?
    };
    if history.is_empty() {
        if !protocol::fresh_user_turn(&delta) && resume.is_none() {
            return Err(expired());
        }
        crate::modules::logger::log_warn("ACP history unavailable, continuing with verified incoming messages only");
    }
    Ok(Transfer {
        history,
        hashes: expected.to_vec(),
        delta,
    })
}
