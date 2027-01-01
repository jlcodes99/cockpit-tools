// Per-instance, bounded background work. The CDP/render loop never awaits disk I/O.
struct InjectionUsagePoller {
    profile_dir: PathBuf,
    dedicated: Option<std::sync::Arc<output_speed::DedicatedMetrics>>,
    active: Vec<String>,
    snapshots: HashMap<String, usage::InjectionUsageSnapshot>,
    recent_accounts: HashMap<String, recent_account::RecentUsedAccount>,
    account_choices: HashMap<String, Value>,
    output_speeds: HashMap<String, output_speed::ThreadOutputSpeed>,
    selections: HashMap<String, output_speed::OutputSpeedSelection>,
    speed_bindings: HashMap<String, String>,
    speed_verified_at: HashMap<String, Instant>,
    pending: HashSet<String>,
    retry_after: HashMap<String, Instant>,
    next_index: usize,
    tasks: JoinSet<(
        String,
        Result<usage::InjectionUsageSnapshot, String>,
        Result<Option<recent_account::RecentUsedAccount>, String>,
        output_speed::SpeedRead,
    )>,
    last_warning: Instant,
}

impl InjectionUsagePoller {
    fn new(profile_dir: &Path) -> Self {
        Self {
            profile_dir: profile_dir.to_path_buf(),
            dedicated: None,
            active: Vec::new(),
            snapshots: HashMap::new(),
            recent_accounts: HashMap::new(),
            account_choices: HashMap::new(),
            output_speeds: HashMap::new(),
            selections: HashMap::new(),
            speed_bindings: HashMap::new(),
            speed_verified_at: HashMap::new(),
            pending: HashSet::new(),
            retry_after: HashMap::new(),
            next_index: 0,
            tasks: JoinSet::new(),
            last_warning: Instant::now() - Duration::from_secs(30),
        }
    }

    fn collect(&mut self) -> Value {
        while let Some(completed) = self.tasks.try_join_next() {
            if let Ok((id, result, recent_result, speed_result)) = completed {
                self.pending.remove(&id);
                let usage_failed = result.is_err();
                let mut failure = None;
                match result {
                    Ok(snapshot) => {
                        self.ensure_cache_slot(&id);
                        self.snapshots.insert(id.clone(), snapshot);
                    }
                    Err(error) => failure = Some(error),
                }
                match recent_result {
                    Ok(Some(account)) => {
                        self.ensure_cache_slot(&id);
                        self.recent_accounts.insert(id.clone(), account);
                    }
                    Ok(None) => {
                        self.recent_accounts.remove(&id);
                    }
                    Err(error) => {
                        if failure.is_none() {
                            failure = Some(error);
                        }
                    }
                }
                let speed_failed = speed_result.result.is_err();
                if let Some(error) = self.accept_speed_result(&id, speed_result) {
                    if failure.is_none() {
                        failure = Some(error)
                    }
                }
                if usage_failed || speed_failed {
                    self.retry_after
                        .insert(id.clone(), Instant::now() + Duration::from_secs(2));
                } else {
                    self.retry_after.remove(&id);
                }
                if let Some(error) = failure {
                    if self.last_warning.elapsed() >= Duration::from_secs(30) {
                        logger::log_warn(&format!("[Codex Usage] 本地用量读取失败: {}", error));
                        self.last_warning = Instant::now();
                    }
                }
            }
        }
        let expired: Vec<_> = self
            .speed_verified_at
            .iter()
            .filter(|(_, verified)| verified.elapsed() > Duration::from_secs(15))
            .map(|(id, _)| id.clone())
            .collect();
        for id in expired {
            self.clear_speed(&id)
        }
        Value::Object(
            self.active
                .iter()
                .filter_map(|id| {
                    let mut value = match self.snapshots.get(id) {
                        Some(snapshot) => serde_json::to_value(snapshot).ok()?,
                        None if self.recent_accounts.contains_key(id)
                            || self.output_speeds.contains_key(id) =>
                        {
                            json!({
                                "threadId": id, "events": [], "currentTurnId": null,
                            })
                        }
                        None => return None,
                    };
                    value.as_object_mut()?.insert(
                        "recentAccount".into(),
                        serde_json::to_value(self.recent_accounts.get(id)).ok()?,
                    );
                    if let Some(choice) = self.account_choices.get(id) {
                        value["accountChoice"] = choice.clone();
                    }
                    value.as_object_mut()?.insert(
                        "outputSpeed".into(),
                        serde_json::to_value(self.output_speeds.get(id)).ok()?,
                    );
                    Some((id.clone(), value))
                })
                .collect(),
        )
    }

    fn clear_speed(&mut self, id: &str) {
        self.output_speeds.remove(id);
        self.speed_bindings.remove(id);
        self.speed_verified_at.remove(id);
    }

    fn accept_speed_result(&mut self, id: &str, read: output_speed::SpeedRead) -> Option<String> {
        let expected = self.selections.get(id).cloned().unwrap_or_default();
        if read.selection != expected {
            // A completed worker for an earlier selection cannot repopulate it.
            return None;
        }
        if let Some(choice) = read.account_choice {
            self.ensure_cache_slot(id);
            self.account_choices.insert(id.to_string(), choice);
        } else {
            self.account_choices.remove(id);
        }
        match read.result {
            Ok(Some(speed))
                if read.binding.is_some()
                    && speed.binding == read.binding
                    && speed.selection == expected
                    && speed.thread_id == id =>
            {
                self.ensure_cache_slot(id);
                self.speed_bindings.insert(id.into(), read.binding.unwrap());
                self.speed_verified_at.insert(id.into(), Instant::now());
                self.output_speeds.insert(id.into(), speed);
                None
            }
            Ok(_) => {
                self.clear_speed(id);
                None
            }
            Err(error) => {
                let trusted = read.transient_failure
                    && read.binding.is_some()
                    && self.speed_bindings.get(id) == read.binding.as_ref()
                    && self
                        .speed_verified_at
                        .get(id)
                        .is_some_and(|verified| verified.elapsed() <= Duration::from_secs(15));
                if !trusted {
                    self.clear_speed(id)
                }
                Some(error)
            }
        }
    }

    fn ensure_cache_slot(&mut self, id: &str) {
        let keys: HashSet<_> = self
            .snapshots
            .keys()
            .chain(self.recent_accounts.keys())
            .chain(self.account_choices.keys())
            .chain(self.output_speeds.keys())
            .cloned()
            .collect();
        if keys.len() >= 32 && !keys.contains(id) {
            if let Some(old) = keys.iter().find(|key| !self.active.contains(key)) {
                self.snapshots.remove(old);
                self.recent_accounts.remove(old);
                self.account_choices.remove(old);
                self.output_speeds.remove(old);
                self.speed_bindings.remove(old);
                self.speed_verified_at.remove(old);
                self.selections.remove(old);
            }
        }
    }

    fn request(&mut self, threads: Vec<String>) {
        self.request_with_selection(
            threads
                .into_iter()
                .map(|id| (id, output_speed::OutputSpeedSelection::default()))
                .collect(),
        );
    }

    fn request_with_selection(
        &mut self,
        threads: Vec<(String, output_speed::OutputSpeedSelection)>,
    ) {
        self.active.clear();
        for (id, selection) in threads {
            // CDP page values are untrusted: never accept a caller-supplied path.
            if uuid::Uuid::parse_str(&id).is_err() || self.active.contains(&id) {
                continue;
            }
            let selection = selection.normalized();
            if self.selections.get(&id) != Some(&selection) {
                // Session aggregates remain valid across model and tier changes.
                // Binding verification and cache expiry still invalidate them.
                self.retry_after.remove(&id);
                self.selections.insert(id.clone(), selection);
            }
            self.active.push(id);
            if self.active.len() == 8 {
                break;
            }
        }
        self.retry_after
            .retain(|id, until| self.active.contains(id) && *until > Instant::now());
        self.account_choices.retain(|id, _| self.active.contains(id));
        self.selections.retain(|id, _| {
            self.active.contains(id)
                || self.pending.contains(id)
                || self.snapshots.contains_key(id)
                || self.recent_accounts.contains_key(id)
                || self.output_speeds.contains_key(id)
        });
        let count = self.active.len();
        if count == 0 {
            return;
        }
        for offset in 0..count {
            if self.tasks.len() >= 2 {
                break;
            }
            let index = (self.next_index + offset) % count;
            let id = &self.active[index];
            if self.pending.contains(id) || self.retry_after.contains_key(id) {
                continue;
            }
            self.pending.insert(id.clone());
            let id = id.clone();
            let profile_dir = self.profile_dir.clone();
            let dedicated = self.dedicated.clone();
            let selection = self.selections.get(&id).cloned().unwrap_or_default();
            self.tasks.spawn(async move {
                let thread_id = id.clone();
                let requested_selection = selection.clone();
                let result = tauri::async_runtime::spawn_blocking(move || {
                    (
                        // Metrics and account labels now come from completed
                        // request summaries. Do not scan rollouts or account
                        // metadata before this latency-sensitive query.
                        Ok(usage::InjectionUsageSnapshot {
                            thread_id: thread_id.clone(),
                            ..Default::default()
                        }),
                        Ok(None),
                        match dedicated {
                            Some(metrics) => metrics.read(&thread_id),
                            None => output_speed::read_output_speed_with_selection(
                                &profile_dir, &thread_id, &requested_selection,
                            ),
                        },
                    )
                })
                .await;
                match result {
                    Ok((usage, account, speed)) => (id, usage, account, speed),
                    Err(error) => {
                        let error = format!("usage worker failed: {}", error);
                        (
                            id,
                            Err(error.clone()),
                            Err(error.clone()),
                            output_speed::SpeedRead::failed(selection, error),
                        )
                    }
                }
            });
        }
        self.next_index = (self.next_index + 2) % count;
    }
}
