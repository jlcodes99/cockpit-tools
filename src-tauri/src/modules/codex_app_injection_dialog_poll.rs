// Dialog requests are independent of the CDP/render loop. In-flight
// blocking reads keep their worker slots until they actually finish, including
// after a tab closes; a UI timeout must not launch unbounded replacement reads.
const INJECTION_DIALOG_ACTIVE_LIMIT: usize = 8;
const INJECTION_DIALOG_CACHE_LIMIT: usize = 16;
const INJECTION_DIALOG_WORKER_LIMIT: usize = 2;
const INJECTION_DIALOG_QUERY_TIMEOUT: Duration = Duration::from_secs(5);

type InjectionDialogReader =
    std::sync::Arc<dyn Fn(&Path, &dialog_data::DialogQuery) -> Result<Value, String> + Send + Sync>;

struct InjectionDialogCacheEntry {
    query: dialog_data::DialogQuery,
    generation: u64,
    last_used: u64,
    deadline: Instant,
    result: Option<Value>,
}

struct InjectionDialogJob {
    query: dialog_data::DialogQuery,
    generation: u64,
}

pub(super) struct InjectionDialogPoller {
    profile_dir: PathBuf,
    active: Vec<String>,
    cache: HashMap<String, InjectionDialogCacheEntry>,
    tasks: JoinSet<Result<Value, String>>,
    jobs: HashMap<tokio::task::Id, InjectionDialogJob>,
    sequence: u64,
    reader: InjectionDialogReader,
    last_warning: Instant,
}

impl InjectionDialogPoller {
    pub(super) fn new(profile_dir: &Path) -> Self {
        Self::with_reader(
            profile_dir,
            std::sync::Arc::new(dialog_data::read_dialog_data),
        )
    }

    fn with_reader(profile_dir: &Path, reader: InjectionDialogReader) -> Self {
        Self {
            profile_dir: profile_dir.to_path_buf(),
            active: Vec::new(),
            cache: HashMap::new(),
            tasks: JoinSet::new(),
            jobs: HashMap::new(),
            sequence: 0,
            reader,
            last_warning: Instant::now() - Duration::from_secs(30),
        }
    }

    pub(super) fn collect(&mut self) -> Value {
        self.collect_completed();
        self.start_pending();
        Value::Object(
            self.active
                .iter()
                .filter_map(|token| {
                    let entry = self.cache.get(token)?;
                    Some((
                        token.clone(),
                        entry
                            .result
                            .clone()
                            .unwrap_or_else(|| Self::status_response(&entry.query, "loading")),
                    ))
                })
                .collect(),
        )
    }

    fn status_response(query: &dialog_data::DialogQuery, status: &str) -> Value {
        let mut value = json!({
            "requestToken": query.request_token,
            "threadId": query.thread_id,
            "scope": query.scope,
            "period": query.period,
            "cursor": query.cursor,
            "view": query.view,
            "binding": query.binding,
        });
        value[status] = json!(true);
        value
    }

    pub(super) fn request(&mut self, queries: Vec<dialog_data::DialogQuery>) {
        self.collect_completed();
        let mut accepted: Vec<dialog_data::DialogQuery> = Vec::new();
        let mut conflicts = HashSet::new();

        for query in queries {
            // Typed values are not necessarily validated: every CDP entry is
            // parsed again before it may consume an active slot or read storage.
            let Some(query) = serde_json::to_value(query)
                .ok()
                .and_then(|value| dialog_data::parse_query(&value))
            else {
                continue;
            };
            let token = &query.request_token;
            if conflicts.contains(token) {
                continue;
            }

            let changed_token = self
                .cache
                .get(token)
                .is_some_and(|entry| entry.query != query)
                || self
                    .jobs
                    .values()
                    .any(|job| job.query.request_token == *token && job.query != query)
                || accepted
                    .iter()
                    .any(|old| old.request_token == *token && *old != query);
            if changed_token {
                // Never expose an old result under a token reused for another
                // thread/scope/cursor, even if both variants occur in one batch.
                accepted.retain(|old| old.request_token != *token);
                conflicts.insert(token.clone());
                continue;
            }
            if accepted.iter().any(|old| old.request_token == *token)
                || accepted.len() >= INJECTION_DIALOG_ACTIVE_LIMIT
            {
                continue;
            }
            accepted.push(query);
        }

        self.active = accepted
            .iter()
            .map(|query| query.request_token.clone())
            .collect();
        // Losing active status invalidates an unfinished read's generation.
        // Completed pages remain in the small LRU cache, but are never sent
        // unless the exact original query is active again.
        self.cache
            .retain(|token, entry| entry.result.is_some() || self.active.contains(token));

        for query in accepted {
            self.sequence = self.sequence.wrapping_add(1);
            if let Some(entry) = self.cache.get_mut(&query.request_token) {
                entry.last_used = self.sequence;
                continue;
            }
            self.ensure_cache_slot();
            self.cache.insert(
                query.request_token.clone(),
                InjectionDialogCacheEntry {
                    query,
                    generation: self.sequence,
                    last_used: self.sequence,
                    deadline: Instant::now() + INJECTION_DIALOG_QUERY_TIMEOUT,
                    result: None,
                },
            );
        }
        self.start_pending();
    }

    fn ensure_cache_slot(&mut self) {
        if self.cache.len() < INJECTION_DIALOG_CACHE_LIMIT {
            return;
        }
        // At most eight entries are active, so a full 16-entry cache always
        // has an inactive eviction candidate.
        if let Some(old) = self
            .cache
            .iter()
            .filter(|(token, _)| !self.active.contains(token))
            .min_by_key(|(_, entry)| entry.last_used)
            .map(|(token, _)| token.clone())
        {
            self.cache.remove(&old);
        }
    }

    fn start_pending(&mut self) {
        self.expire_pending();
        for token in &self.active {
            if self.tasks.len() >= INJECTION_DIALOG_WORKER_LIMIT {
                break;
            }
            let Some(entry) = self.cache.get(token) else {
                continue;
            };
            if entry.result.is_some()
                || self
                    .jobs
                    .values()
                    .any(|job| job.query.request_token == *token)
            {
                continue;
            }
            let query = entry.query.clone();
            let job = InjectionDialogJob {
                query: query.clone(),
                generation: entry.generation,
            };
            let profile_dir = self.profile_dir.clone();
            let reader = self.reader.clone();
            let handle = self
                .tasks
                .spawn_blocking(move || reader(&profile_dir, &query));
            self.jobs.insert(handle.id(), job);
        }
    }

    fn expire_pending(&mut self) {
        let now = Instant::now();
        let mut expired = false;
        for entry in self.cache.values_mut() {
            if entry.result.is_none() && now >= entry.deadline {
                // This deadline includes time spent waiting for a worker.
                // Settling the UI result does not cancel a blocking read or
                // release its physical worker slot. Late completions lose.
                entry.result = Some(Self::status_response(&entry.query, "error"));
                expired = true;
            }
        }
        if expired && self.last_warning.elapsed() >= Duration::from_secs(30) {
            logger::log_warn(
                "[Codex Usage Dialog] 本地统计读取超时，已返回失败并保留未结束的后台任务槽位",
            );
            self.last_warning = now;
        }
    }

    fn collect_completed(&mut self) {
        self.expire_pending();
        while let Some(completed) = self.tasks.try_join_next_with_id() {
            let (task_id, result) = match completed {
                Ok((task_id, result)) => (task_id, result),
                Err(error) => (error.id(), Err(format!("dialog worker failed: {error}"))),
            };
            let Some(job) = self.jobs.remove(&task_id) else {
                continue;
            };
            let token = &job.query.request_token;
            if !self.active.contains(token) {
                continue;
            }
            let Some(entry) = self.cache.get_mut(token) else {
                continue;
            };
            if entry.generation != job.generation
                || entry.query != job.query
                || entry.result.is_some()
            {
                continue;
            }
            entry.result = Some(match result {
                Ok(value) => value,
                Err(error) => {
                    if self.last_warning.elapsed() >= Duration::from_secs(30) {
                        logger::log_warn(&format!(
                            "[Codex Usage Dialog] 本地统计读取失败: {error}"
                        ));
                        self.last_warning = Instant::now();
                    }
                    // Keep a failure distinct from an empty successful query.
                    // Retrying requires a new token, not another CDP poll.
                    Self::status_response(&entry.query, "error")
                }
            });
        }
    }
}
