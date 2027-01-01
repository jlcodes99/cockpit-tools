//! Local-only conversation account picker. The renderer receives display
//! fields and scoped references, never an API key, credential or file path.
//! Runs in the existing bounded dialog workers, outside the logs transaction.
use super::*;
use crate::models::codex_local_access::CodexLocalAccessCollection;
use crate::modules::codex_local_access::{
    injection_choice_members, injection_display_read_account,
};
use crate::modules::codex_native_api::identity::thread_choice::{self, ThreadChoice};
use crate::modules::secure_account_storage;
use rusqlite::OpenFlags;

const ACCOUNT_PAGE: usize = 12;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in crate::modules) struct Request {
    driver: String,
    page: u32,
    target: Option<String>,
    revision: Option<i64>,
}

impl Request {
    pub(super) fn valid(&self, has_thread: bool) -> bool {
        matches!(self.driver.as_str(), "codex" | "workbuddy" | "antigravity")
            && match (&self.target, self.revision) {
                (None, None) => true,
                (Some(target), Some(revision)) => {
                    let reference = target.strip_prefix("draft:").unwrap_or(target);
                    has_thread
                        && (target == reference || revision == 0)
                        && (0..=MAX_SAFE_INTEGER).contains(&revision)
                        && (target == "auto"
                            || (reference.len() == 64
                                && reference.bytes().all(|b| b.is_ascii_hexdigit())))
                }
                _ => false,
            }
    }
}

struct Scope<'a> {
    data: &'a Path,
    caller: &'a str,
    binding: &'a str,
    thread: &'a str,
    members: Vec<String>,
    service_port: u16,
    paused: HashSet<String>,
    conn: Connection,
}

fn driver(id: &str) -> &'static str {
    injection_acp_member(id).map_or("codex", |(platform, _)| platform.slug())
}

impl<'a> Scope<'a> {
    fn open(
        data: &'a Path,
        scope: &'a RequestScope,
        query: &'a DialogQuery,
    ) -> Result<Option<Self>, String> {
        let Some(binding) = query.binding.as_deref() else {
            return Ok(None);
        };
        let thread = query.thread_id.as_deref().unwrap_or("");
        if !choice_available(scope, query.thread_id.as_deref()) {
            return Ok(None);
        }
        let raw = read_small_file(&data.join("codex_local_access.json"))?
            .ok_or("missing service configuration")?;
        let config: CodexLocalAccessCollection =
            serde_json::from_str(&raw).map_err(|_| "invalid service configuration")?;
        let write = query.choice.as_ref().is_some_and(|q| q.target.is_some());
        Self::load(data, scope, binding, thread, &config, write)
    }

    fn load(
        data: &'a Path, scope: &'a RequestScope, binding: &'a str, thread: &'a str,
        config: &CodexLocalAccessCollection, write: bool,
    ) -> Result<Option<Self>, String> {
        let Some(members) = injection_choice_members(config, &scope.key_id) else {
            return Ok(None);
        };
        let flags = if write {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        };
        // Only the native listener creates or migrates this database.
        let database = data.join("codex_native_api/identity.sqlite");
        if !database.try_exists().map_err(|e| e.to_string())? {
            return Ok(None);
        }
        let conn = Connection::open_with_flags(database, flags)
            .map_err(|_| "conversation preferences unavailable")?;
        conn.busy_timeout(Duration::from_millis(150))
            .map_err(|e| e.to_string())?;
        Ok(Some(Self {
            data,
            caller: &scope.key_id,
            binding,
            thread,
            members,
            service_port: config.port,
            conn,
            paused: config.paused_account_ids.iter().cloned().collect(),
        }))
    }

    fn reference(&self, id: &str) -> String {
        self.scoped_reference(self.thread, id)
    }

    fn scoped_reference(&self, thread: &str, id: &str) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("{}\0{}\0{id}", self.binding, thread))
        )
    }

    fn entry(&self, id: &str) -> Value {
        let mut row = card(self.data, id, self.service_port).unwrap_or_else(|| json!({"unavailable":true}));
        row["driver"] = json!(driver(id));
        row["reference"] = json!(self.reference(id));
        row["paused"] = json!(self.paused.contains(id));
        row
    }

    fn selection(&self, choice: ThreadChoice) -> Value {
        // The next request clears a removed preference. Keep the saved
        // revision so a new selection can still win before that request.
        let selected = choice.account
            .filter(|id| self.members.contains(id))
            .map(|id| self.entry(&id));
        json!({"revision":choice.revision, "selected":selected})
    }

    fn read_choice(&self) -> Result<ThreadChoice, String> {
        if self.thread.is_empty() {
            return Ok(ThreadChoice::default());
        }
        thread_choice::read(&self.conn, self.caller, self.thread)
            .map_err(|e| e.to_string())
    }

    fn current(&self) -> Result<Value, String> {
        self.read_choice().map(|choice| self.selection(choice))
    }
}

// The footer follows the next request, even when the conversation has no
// successful request yet. Keep names and references in the explicit dialog.
pub(in crate::modules::codex_app_injection) fn footer_choice(
    root: &Path, scope: &RequestScope, binding: &str, thread: &str,
    config: &CodexLocalAccessCollection,
) -> Result<Option<Value>, String> {
    if !choice_available(scope, Some(thread)) {
        return Ok(None);
    }
    let Some(reader) = Scope::load(root, scope, binding, thread, config, false)? else {
        return Ok(None);
    };
    let choice = reader.read_choice()?;
    // Other platforms already have a separate per-chat quota adapter. Do
    // not decrypt and project their full account cards on each footer poll.
    if choice.account.as_deref().is_some_and(|id| driver(id) != "codex") {
        return Ok(None);
    }
    let mut value = reader.selection(choice);
    if let Some(selected) = value["selected"].as_object_mut() {
        selected.retain(|key, _| matches!(key.as_str(),
            "driver" | "fiveHour" | "weekly" | "exhausted" | "reserveExhausted" |
            "stale" | "paused" | "unavailable"));
    }
    value["binding"] = json!(binding);
    Ok(Some(value))
}

fn card(data: &Path, id: &str, service_port: u16) -> Option<Value> {
    if !safe_account_id(id) {
        return None;
    }
    if let Some((platform, source)) = injection_acp_member(id) {
        let dir = data.join(match platform {
            AcpLaunchPlatform::Workbuddy => "workbuddy_accounts",
            AcpLaunchPlatform::Antigravity => "accounts",
        });
        let path = dir.join(format!("{source}.json"));
        let metadata = std::fs::symlink_metadata(&path).ok()?;
        if !std::fs::symlink_metadata(&dir).ok()?.is_dir()
            || !metadata.is_file()
            || metadata.len() > 4 * 1024 * 1024
        {
            return None;
        }
        let key = secure_account_storage::local_vault_key_path(data);
        match std::fs::symlink_metadata(&key) {
            Ok(meta) if !meta.is_file() || meta.len() > 4096 => return None,
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return None,
            _ => {}
        }
        // Reuse the same ACP plan / window extraction as the desktop footer.
        let (snapshot, unavailable) = match platform {
            AcpLaunchPlatform::Workbuddy => {
                let account: crate::models::workbuddy::WorkbuddyAccount =
                    secure_account_storage::read_account_file_readonly(&path, &key).ok()?;
                if account.id != source {
                    return None;
                }
                (
                    super::super::acp::workbuddy_snapshot(&account),
                    account.access_token.trim().is_empty()
                        || account
                            .enterprise_id
                            .as_deref()
                            .is_some_and(|v| !v.trim().is_empty()),
                )
            }
            AcpLaunchPlatform::Antigravity => {
                let account: crate::models::Account =
                    secure_account_storage::read_account_file_readonly(&path, &key).ok()?;
                if account.id != source {
                    return None;
                }
                (
                    super::super::acp::antigravity_snapshot(&account),
                    account.disabled
                        || account.pending_oauth
                        || account.token.refresh_token.trim().is_empty(),
                )
            }
        };
        // Keep only display data needed by the footer's model-to-window resolver.
        let field = |value: &Value| text(value.as_str().map(str::to_owned));
        let windows = snapshot["windows"].as_array().into_iter().flatten().take(32)
            .map(|w| json!({"id":field(&w["id"]),"remainingPercent":w["remainingPercent"],"remainingAmount":w["remainingAmount"]}))
            .collect::<Vec<_>>();
        let groups = snapshot["groups"].as_array().into_iter().flatten().take(16).map(|group| {
            let models = group["models"].as_array().into_iter().flatten().take(64)
                .filter_map(field).collect::<Vec<_>>();
            let windows = group["windows"].as_array().into_iter().flatten().take(8)
                .map(|w| json!({"id":field(&w["id"]), "period":field(&w["period"]), "percentage":w["percentage"]}))
                .collect::<Vec<_>>();
            json!({"id":field(&group["id"]), "name":field(&group["name"]), "models":models, "windows":windows})
        }).collect::<Vec<_>>();
        return Some(json!({"name":safe_display_name(field(&snapshot["name"])),
            "plan":field(&snapshot["plan"]),"credits":snapshot["credits"],"windows":windows,"groups":groups,
            "stale":snapshot["stale"],"unavailable":unavailable}));
    }
    if !std::fs::symlink_metadata(data.join("codex_accounts"))
        .ok()?
        .is_dir()
    {
        return None;
    }
    let account = injection_display_read_account(data, id)?;
    let name = safe_display_name(account.account_name.clone())
        .or_else(|| safe_display_name(Some(account.display_name(""))));
    let plan = account
        .plan_type
        .as_deref()
        .or(account.auth_file_plan_type.as_deref())
        .or_else(|| account.is_api_key_auth().then_some("API_KEY"));
    let quota = account.quota.as_ref();
    let (exhausted, reserve_exhausted) =
        crate::modules::codex_local_access::injection_quota_exhausted(&account, service_port);
    let percentage = |value: i32, present: Option<bool>| {
        (present != Some(false) && (0..=100).contains(&value)).then_some(value)
    };
    Some(
        json!({"name":name, "plan":text(plan.map(str::to_owned)), "stale":account.quota_error.is_some(),
        "exhausted":exhausted, "reserveExhausted":reserve_exhausted,
        "fiveHour":quota.and_then(|q| percentage(q.hourly_percentage,q.hourly_window_present)),
        "weekly":quota.and_then(|q| percentage(q.weekly_percentage,q.weekly_window_present)),
        "unavailable":account.requires_reauth || account.is_web_session_auth()}),
    )
}

pub(super) fn overview(
    data: &Path,
    scope: &RequestScope,
    query: &DialogQuery,
) -> Result<Option<Value>, String> {
    Scope::open(data, scope, query)?
        .map(|s| s.current())
        .transpose()
}

pub(super) fn query(
    profile: &Path,
    data: &Path,
    scope: &RequestScope,
    query: &DialogQuery,
) -> Result<Value, String> {
    let Some(mut session) = Scope::open(data, scope, query)? else {
        return Ok(unavailable(query, "binding_changed"));
    };
    let request = query.choice.as_ref().ok_or("missing account request")?;
    let mut output = response(query, true);
    let mut members = session
        .members
        .iter()
        .filter(|id| driver(id) == request.driver);
    if let Some(target) = &request.target {
        let id = if target == "auto" {
            None
        } else {
            let Some(id) = members.find(|id| match target.strip_prefix("draft:") {
                Some(reference) => session.scoped_reference("", id) == reference,
                None => session.reference(id) == *target,
            }) else {
                return Ok(unavailable(query, "choice_unavailable"));
            };
            let row = session.entry(id);
            if row["unavailable"] == true || row["paused"] == true {
                return Ok(unavailable(query, "choice_unavailable"));
            }
            Some(id.as_str())
        };
        if super::super::output_speed::binding_snapshot(profile)? != query.binding {
            return Ok(unavailable(query, "binding_changed"));
        }
        let saved = thread_choice::set(
            &mut session.conn,
            session.caller,
            query.thread_id.as_deref().ok_or("missing conversation")?,
            request.revision.ok_or("missing revision")?,
            id,
        )
        .map_err(|e| e.to_string())?;
        let Some(saved) = saved else {
            return Ok(unavailable(query, "choice_changed"));
        };
        output["accountChoice"] = session.selection(saved);
    } else {
        output["accountChoice"] = session.current()?;
        let mut page = members.skip((request.page as usize).saturating_mul(ACCOUNT_PAGE));
        let items: Vec<_> = page
            .by_ref()
            .take(ACCOUNT_PAGE)
            .map(|id| session.entry(id))
            .collect();
        output["members"] = json!({"items":items,"page":request.page,"more":page.next().is_some()});
    }
    Ok(output)
}
