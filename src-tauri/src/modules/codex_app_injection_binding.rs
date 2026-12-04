//! Resolve service identity and selected model off the injection/render loop.
use super::*;

const READ_TIMEOUT: Duration = Duration::from_secs(2);
const RETAIN_VERIFIED_FOR: Duration = Duration::from_secs(15);
type BindingResult = Result<(Option<String>, output_speed::OutputSpeedSelection), String>;
type BindingReader = std::sync::Arc<dyn Fn(&Path) -> BindingResult + Send + Sync>;

pub(super) struct BindingPoller {
    profile: PathBuf,
    task: JoinSet<(Instant, BindingResult)>,
    task_started: Option<Instant>,
    task_expired: bool,
    reader: BindingReader,
    binding: Option<String>,
    selection: output_speed::OutputSpeedSelection,
    initialized: bool,
    verified: bool,
    verified_at: Instant,
    warned_at: Instant,
}

impl BindingPoller {
    pub(super) fn new(profile: &Path) -> Self {
        Self::with_reader(profile, std::sync::Arc::new(read_binding))
    }

    fn with_reader(profile: &Path, reader: BindingReader) -> Self {
        Self {
            profile: profile.into(),
            task: JoinSet::new(),
            task_started: None,
            task_expired: false,
            reader,
            binding: None,
            selection: output_speed::OutputSpeedSelection::default(),
            initialized: false,
            verified: false,
            verified_at: Instant::now() - Duration::from_secs(30),
            warned_at: Instant::now() - Duration::from_secs(30),
        }
    }

    pub(super) fn collect(&mut self) -> Value {
        if let Some(result) = self.task.try_join_next() {
            self.initialized = true;
            if let Ok((finished, _)) = &result {
                self.task_expired |= self.task_started.is_some_and(|started| {
                    finished.saturating_duration_since(started) >= READ_TIMEOUT
                });
            }
            self.task_started = None;
            match result {
                // A late successful read must not overwrite the already-settled
                // error. Its physical slot is released only on real completion.
                _ if self.task_expired => self.read_failed("timeout"),
                Ok((_, Ok((binding, selection)))) => {
                    self.binding = binding;
                    self.selection = selection;
                    self.verified = self.binding.is_some();
                    self.verified_at = Instant::now();
                }
                Ok((_, Err(_))) => self.read_failed("config_read"),
                Err(_) => self.read_failed("worker_join"),
            }
        }
        if !self.task_expired
            && self
                .task_started
                .is_some_and(|started| started.elapsed() >= READ_TIMEOUT)
        {
            self.task_expired = true;
            self.initialized = true;
            self.read_failed("timeout");
        }
        // Expire even while a physical read remains blocked; no further error
        // completion is needed to settle loading or invalidate old identity.
        if !self.verified && self.verified_at.elapsed() >= RETAIN_VERIFIED_FOR {
            self.binding = None;
            self.selection = output_speed::OutputSpeedSelection::default();
        }
        if self.task.is_empty() {
            let profile = self.profile.clone();
            let reader = self.reader.clone();
            self.task_started = Some(Instant::now());
            self.task_expired = false;
            self.task.spawn_blocking(move || {
                let result = reader(&profile);
                (Instant::now(), result)
            });
        }
        json!({"binding":self.binding,"model":self.selection.model,
            "serviceTier":self.selection.service_tier,"available":self.verified,
            "error":self.initialized && !self.verified,
            "pending":!self.initialized})
    }

    pub(super) fn selection(&self) -> output_speed::OutputSpeedSelection {
        self.selection.clone()
    }

    fn read_failed(&mut self, error: &str) {
        self.verified = false;
        if self.warned_at.elapsed() >= Duration::from_secs(30) {
            logger::log_warn(&format!("[Codex Usage] 服务绑定读取失败: {error}"));
            self.warned_at = Instant::now();
        }
    }
}

fn read_binding(profile: &Path) -> BindingResult {
    let before = output_speed::binding_snapshot(profile)?;
    let selection = output_speed::read_profile_selection(profile)?;
    let valid = match recent_account::open_gateway_logs(profile)? {
        Some((conn, scope)) => dialog_data::matches_local_service(profile, &conn, &scope)?,
        None => false,
    };
    let binding = (valid && output_speed::binding_snapshot(profile)? == before)
        .then_some(before)
        .flatten();
    Ok((binding, selection))
}
