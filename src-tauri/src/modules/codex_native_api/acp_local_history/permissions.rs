//! The request describes the turn. Only its matching local Codex rollout can
//! grant a native CLI access to the host workspace.
use super::*;
use std::io::{Read, Seek, SeekFrom};

pub(super) fn requests_full_access(metadata: &Value) -> bool {
    metadata["sandbox_mode"] == "danger-full-access" && metadata["auto_review_enabled"] == false
}

impl LocalProfile {
    pub(in super::super) async fn full_access_workspace(
        &self,
        caller: &str,
        thread: &str,
        turn: Option<&str>,
    ) -> Option<PathBuf> {
        if !self.requests_full_access || caller != self.scope() || self.turn.as_deref() != turn {
            return None;
        }
        let thread = self.client_thread(thread)?;
        let turn = turn?.to_owned();
        let home = self.home.clone();
        tokio::time::timeout(
            Duration::from_secs(1),
            tokio::task::spawn_blocking(move || {
                let path = rollout::active_path(&home, thread)?;
                active_workspace(&path, &turn)
            }),
        )
        .await
        .ok()?
        .ok()?
    }
}

// Inspect the newest turn only. Stop at a completed/aborted turn, even if
// earlier turns have the same workspace and unrestricted permissions.
fn active_workspace(path: &Path, turn: &str) -> Option<PathBuf> {
    const BOUNDARIES: &[&str] = &[
        "task_started",
        "turn_started",
        "task_complete",
        "turn_complete",
        "turn_aborted",
        "thread_rolled_back",
    ];
    let mut file = std::fs::File::open(path).ok()?;
    let mut end = file.metadata().ok()?.len();
    let deadline = std::time::Instant::now() + Duration::from_millis(750);
    let mut partial = Vec::new();
    let start = end.saturating_sub(super::rollout::MAX_SCAN as u64);
    let mut block = vec![0; 64 * 1024];
    // Skip long tool output without collecting it. If the context itself
    // cannot be verified, leave execution with Codex.
    while end > start && std::time::Instant::now() < deadline {
        let n = (end - start).min(block.len() as u64) as usize;
        end -= n as u64;
        file.seek(SeekFrom::Start(end)).ok()?;
        file.read_exact(&mut block[..n]).ok()?;
        let mut lines = block[..n].rsplit(|b| *b == b'\n').peekable();
        while let Some(line) = lines.next() {
            let mut record = line.to_vec();
            record.extend_from_slice(&partial);
            partial.clear();
            if lines.peek().is_none() && end != 0 {
                record.truncate(block.len());
                partial = record;
                break;
            }
            if record.is_empty() {
                continue;
            }
            // JSON object field order differs across Codex builds. Match the
            // record type in the parsed envelope, never in user/tool text.
            let text = String::from_utf8_lossy(&record);
            if !text.contains("\"turn_context\"")
                && !(text.contains("\"event_msg\"")
                    && BOUNDARIES.iter().any(|kind| text.contains(kind)))
            {
                continue;
            }
            let row: Value = serde_json::from_slice(&record).ok()?;
            let p = &row["payload"];
            if row["type"] == "event_msg"
                && p["type"]
                    .as_str()
                    .is_some_and(|kind| BOUNDARIES.contains(&kind))
            {
                return None;
            }
            if row["type"] == "turn_context" {
                if p["turn_id"] != turn
                    || p["approval_policy"] != "never"
                    || p["sandbox_policy"]["type"] != "danger-full-access"
                    || p["permission_profile"]["type"] != "disabled"
                    || p["active_permission_profile"]["id"]
                        .as_str()
                        .is_some_and(|id| id != ":danger-full-access")
                {
                    return None;
                }
                let cwd = Path::new(p["cwd"].as_str()?);
                return (cwd.is_absolute() && cwd.is_dir()).then(|| cwd.to_owned());
            }
        }
    }
    None
}

#[cfg(test)]
impl LocalProfile {
    pub(crate) fn fixture_permissions(&mut self, cwd: &Path, turn: &str, mode: &str, auto: bool) {
        use serde_json::json;
        self.turn = Some(turn.into());
        self.requests_full_access = requests_full_access(&json!({
            "sandbox_mode":mode, "auto_review_enabled":auto
        }));
        self.write_fixture(
            self.thread.as_deref().unwrap(),
            &[
                json!({"type":"event_msg","payload":{"type":"task_started","turn_id":turn}}),
                json!({"type":"turn_context","payload":{"turn_id":turn,"cwd":cwd,
                "approval_policy":"never","sandbox_policy":{"type":mode},
                "permission_profile":{"type":"disabled"},
                "active_permission_profile":{"id":":danger-full-access"}}}),
            ],
        );
    }
}

#[cfg(test)]
#[tokio::test]
async fn acp_permissions_require_current_active_matching_turn_and_profile() {
    use serde_json::json;
    use std::io::Write;
    let root = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4();
    let thread = id.to_string();
    let mut local =
        LocalProfile::fixture(root.path().join("home"), root.path().join("api"), &thread);
    local.fixture_permissions(root.path(), "now", "danger-full-access", false);
    let path = rollout::active_path(&local.home, id).unwrap();
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    writeln!(
        f,
        "{}",
        json!({"type":"response_item","payload":{"output":"x".repeat(230000)}})
    )
    .unwrap();
    writeln!(
        f,
        r#"{{"type":"event_msg","payload":{{"type":"item_completed","output":"{}"}}}}"#,
        "y".repeat(190000)
    )
    .unwrap();
    let resolve = |turn| local.full_access_workspace(local.scope(), &thread, turn);
    assert!(resolve(None).await.is_none());
    assert!(resolve(Some("old")).await.is_none());
    assert!(local
        .full_access_workspace("other", &thread, Some("now"))
        .await
        .is_none());
    assert!(local
        .full_access_workspace(local.scope(), "other", Some("now"))
        .await
        .is_none());
    assert_eq!(resolve(Some("now")).await.as_deref(), Some(root.path()));
    writeln!(
        f,
        "{}",
        json!({"type":"event_msg","payload":{"type":"task_complete","turn_id":"now"}})
    )
    .unwrap();
    assert!(resolve(Some("now")).await.is_none());
    local.fixture_permissions(root.path(), "now", "workspace-write", false);
    local.requests_full_access = true;
    assert!(local
        .full_access_workspace(local.scope(), &thread, Some("now"))
        .await
        .is_none());
    assert!(!requests_full_access(
        &json!({"sandbox_mode":"danger-full-access","auto_review_enabled":true})
    ));
    assert!(!requests_full_access(&json!({"approval_policy":"never"})));
}
