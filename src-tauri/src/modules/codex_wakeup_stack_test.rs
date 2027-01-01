use super::*;
use base64::Engine as _;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

#[test]
fn codex_wakeup_runs_on_2mib_tokio_worker_stack_without_overflow() {
    const CHILD_DATA_DIR: &str = "COCKPIT_WAKEUP_STACK_TEST_CHILD_DIR";
    let Some(data_dir) = std::env::var_os(CHILD_DATA_DIR) else {
        let data_dir = tempfile::tempdir().unwrap();
        let test_name = format!(
            "{}::codex_wakeup_runs_on_2mib_tokio_worker_stack_without_overflow",
            module_path!().split_once("::").unwrap().1
        );
        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        cmd.args(["--exact", &test_name, "--nocapture"])
            .env(CHILD_DATA_DIR, data_dir.path())
            .env("COCKPIT_TOOLS_TEST_DATA_DIR", data_dir.path())
            .env("COCKPIT_TOOLS_DATA_DIR", data_dir.path())
            .env("HOME", data_dir.path())
            .env("XDG_DATA_HOME", data_dir.path().join("xdg_data"))
            .env("XDG_CONFIG_HOME", data_dir.path().join("xdg_config"))
            .env("CODEX_HOME", data_dir.path().join(".codex"));
        for var in [
            "http_proxy",
            "https_proxy",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "all_proxy",
            "ALL_PROXY",
            "no_proxy",
            "NO_PROXY",
        ] {
            cmd.env_remove(var);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let output = cmd.output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "isolated child failed (status={:?}):\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        );
        return;
    };

    let data_dir = PathBuf::from(data_dir);
    assert_eq!(crate::modules::account::get_data_dir().unwrap(), data_dir);

    // Bind a local mock proxy that immediately returns 502 on CONNECT so
    // reqwest exercises the full transport/HTTP stack offline.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy_addr = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let stop_proxy = Arc::new(AtomicBool::new(false));
    let stop_proxy_thread = Arc::clone(&stop_proxy);
    let attempts = Arc::new(AtomicUsize::new(0));
    let proxy_attempts = Arc::clone(&attempts);
    let proxy_thread = std::thread::spawn(move || {
        while !stop_proxy_thread.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    proxy_attempts.fetch_add(1, Ordering::Relaxed);
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf);
                    let _ = stream.write_all(
                            b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
                        );
                    let _ = stream.flush();
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });

    let config_json = serde_json::json!({
        "global_proxy_enabled": true,
        "global_proxy_url": format!("http://{proxy_addr}"),
        "global_proxy_no_proxy": ""
    });
    std::fs::write(
        data_dir.join("config.json"),
        serde_json::to_vec_pretty(&config_json).unwrap(),
    )
    .unwrap();

    let access_token = format!(
        "e30.{}.sig",
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"exp":4102444800}"#)
    );
    let now = chrono::Utc::now().timestamp();
    let mut account = crate::models::codex::CodexAccount::new(
        "acc-wakeup-stack-test".to_string(),
        "wakeup-stack-test@example.invalid".to_string(),
        crate::models::codex::CodexTokens {
            id_token: String::new(),
            access_token,
            refresh_token: None,
        },
    );
    account.requires_reauth = false;
    account.token_updated_at = Some(now);
    account.usage_updated_at = Some(now);
    account.quota = Some(
        serde_json::from_value(serde_json::json!({
            "hourly_percentage": 0, "hourly_window_present": true, "hourly_reset_time": now + 900,
            "weekly_percentage": 50,
            "raw_data": {"rate_limit": {"primary_window": {"used_percent": 100}}}
        }))
        .unwrap(),
    );
    std::fs::create_dir_all(data_dir.join("codex_accounts")).unwrap();
    let mut index = codex_account::load_account_index();
    index
        .accounts
        .push(crate::models::codex::CodexAccountSummary {
            id: account.id.clone(),
            email: account.email.clone(),
            plan_type: account.plan_type.clone(),
            subscription_active_until: account.subscription_active_until.clone(),
            created_at: account.created_at,
            last_used: account.last_used,
        });

    let task = codex_wakeup::CodexWakeupTask {
        id: "task-wakeup-stack-test".to_string(),
        name: "Wakeup Stack Test".to_string(),
        enabled: true,
        account_ids: vec![account.id.clone()],
        use_api_service_pool: false,
        session_ids: None,
        prompt: Some("hi".to_string()),
        model: None,
        model_display_name: None,
        model_reasoning_effort: None,
        schedule: codex_wakeup::CodexWakeupSchedule {
            kind: "interval".to_string(),
            daily_time: None,
            weekly_days: Vec::new(),
            weekly_time: None,
            interval_hours: Some(1),
            quota_reset_window: None,
            quota_reset_delay_minutes: None,
            account_stagger_minutes: None,
            startup_delay_minutes: None,
        },
        created_at: now - 7200,
        updated_at: now - 7200,
        last_run_at: None,
        last_status: None,
        last_message: None,
        last_success_count: None,
        last_failure_count: None,
        last_duration_ms: None,
        next_run_at: None,
        stagger_progress: None,
        quota_reset_plan: None,
        execution_mode: Some("auto".to_string()),
        confirm_timeout_minutes: None,
    };
    let mut reset_task = task.clone();
    reset_task.id = "reset".into();
    reset_task.schedule.kind = "quota_reset".into();
    // The reset event and the interval task need different window histories.
    codex_account::save_account(&account).unwrap();
    let mut blocked = account.clone();
    blocked.id = "blocked".into();
    blocked.email = "blocked@example.invalid".into();
    reset_task.account_ids = vec![blocked.id.clone()];
    blocked.quota = Some(
        serde_json::from_value(serde_json::json!({
            "hourly_percentage": 0, "hourly_window_present": true, "hourly_reset_time": now - 60,
            "weekly_percentage": 0, "weekly_window_present": true, "weekly_reset_time": now + 3600
        }))
        .unwrap(),
    );
    let mut ready = blocked.clone();
    ready.id = "ready".into();
    ready.email = "ready@example.invalid".into();
    ready.quota.as_mut().unwrap().weekly_percentage = 50;
    for extra in [&blocked, &ready] {
        codex_account::save_account(extra).unwrap();
        let mut summary = index.accounts.last().unwrap().clone();
        summary.id = extra.id.clone();
        summary.email = extra.email.clone();
        index.accounts.push(summary);
    }
    codex_account::save_account_index(&index).unwrap();
    let timing = quota_reset_timing(&reset_task, now);
    assert_eq!(timing.due, None);
    assert_eq!(timing.next, Some(now + 3600));
    assert_eq!(quota_reset_timing(&reset_task, now + 3600).due, Some(now + 3600));
    reset_task.schedule.quota_reset_delay_minutes = Some(2);
    assert_eq!(quota_reset_timing(&reset_task, now + 3600).due, None);
    reset_task.schedule.quota_reset_delay_minutes = None;

    reset_task.account_ids.push(ready.id.clone());

    let mut state = codex_wakeup::CodexWakeupState::default();
    state.enabled = true;
    state.tasks.push(task);
    state.tasks.push(reset_task);
    codex_wakeup::save_state(&state).unwrap();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_stack_size(2 * 1024 * 1024)
        .enable_all()
        .build()
        .unwrap();
    tauri::async_runtime::set(rt.handle().clone());

    rt.block_on(async {
        // The proxy rejects the live quota request. A cached zero must not
        // suppress the actual wakeup or turn a transport failure into a skip.
        let due = run_task(
            None, "task-wakeup-stack-test", "scheduled", None, Some(ScheduledRun::Due(now - 3600)),
        ).await.unwrap().unwrap();
        assert_eq!(due.failure_count, 1);
        assert!(due.records[0].quota_refresh_error.is_some());
        assert!(attempts.load(Ordering::Relaxed) > 0);
        let saved = codex_wakeup::get_task("task-wakeup-stack-test").unwrap().unwrap();
        assert_eq!(current_due_at(&saved, Local::now()), None);

        let scheduled = tokio::spawn(async {
            run_task(None, "task-wakeup-stack-test", "scheduled", None, None).await
        })
        .await
        .unwrap()
        .unwrap();
        assert_eq!(
            scheduled.expect("scheduled task dispatched").failure_count,
            1
        );

        let manual = tokio::spawn(async {
            run_task_now(None, "task-wakeup-stack-test", "manual_task", None).await
        })
        .await
        .unwrap()
        .unwrap();
        assert_eq!(manual.records.len(), 1);
        assert_eq!(manual.failure_count, 1);
        assert!(manual.records[0].quota_refresh_error.is_some());
    });

    let saved_task = codex_wakeup::get_task("task-wakeup-stack-test")
        .unwrap()
        .expect("task should remain in isolated state");
    assert_eq!(saved_task.last_failure_count, Some(1));

    let batch = rt
        .block_on(run_task(
            None,
            "reset",
            "quota_reset",
            None,
            Some(ScheduledRun::Due(now - 60)),
        ))
        .unwrap()
        .unwrap();
    assert_eq!(batch.records.len(), 1);
    assert_eq!(batch.records[0].account_id, ready.id);

    rt.block_on(async {
        tokio::spawn(staggered_scheduler_with_mock_proxy(account, saved_task))
            .await
            .unwrap();
    });

    stop_proxy.store(true, Ordering::Release);
    let _ = proxy_thread.join();
}

async fn run_stagger_tick(task_id: &str) -> Option<codex_wakeup::CodexWakeupBatchResult> {
    run_task(
        None,
        task_id,
        "quota_reset",
        None,
        Some(ScheduledRun::Stagger),
    )
    .await
    .unwrap()
}

// Runs only in the isolated child above, with all HTTP requests pointed at its
// loopback proxy. Exercise the scheduler, native batch, history and rules together.
async fn staggered_scheduler_with_mock_proxy(
    mut anchor: crate::models::codex::CodexAccount,
    mut task: codex_wakeup::CodexWakeupTask,
) {
    let now = chrono::Utc::now().timestamp();
    let quota = |reset: i64| -> CodexQuota {
        serde_json::from_value(serde_json::json!({
            "hourly_percentage": 100, "weekly_percentage": 100, "hourly_reset_time": reset
        }))
        .unwrap()
    };
    let mut other = anchor.clone();
    other.id = "aaa-follower".into();
    other.email = "follower@example.invalid".into();
    other.quota = Some(quota(now - 300));
    codex_account::save_account(&other).unwrap();
    let mut index = codex_account::load_account_index();
    let mut summary = index
        .accounts
        .iter()
        .find(|a| a.id == anchor.id)
        .unwrap()
        .clone();
    summary.id = other.id.clone();
    summary.email = other.email.clone();
    index.accounts.push(summary);
    codex_account::save_account_index(&index).unwrap();

    anchor.quota = Some(quota(now + 3600));
    codex_account::save_account(&anchor).unwrap();
    task.id = "stagger-proxy".into();
    task.schedule.kind = "quota_reset".into();
    task.schedule.account_stagger_minutes = Some(10);
    task.account_ids = vec![anchor.id.clone(), other.id.clone(), anchor.id.clone()];
    let mut state = codex_wakeup::load_state().unwrap();
    state.tasks.push(task.clone());
    let saved = codex_wakeup::save_state(&state).unwrap();
    let saved = saved.tasks.iter().find(|t| t.id == task.id).unwrap();
    assert_eq!(saved.account_ids, [anchor.id.clone(), other.id.clone()]);
    assert_eq!(saved.next_run_at, Some(now + 3600));
    assert!(run_stagger_tick(&task.id).await.is_none());
    anchor.quota = Some(quota(now - 60));
    codex_account::save_account(&anchor).unwrap();
    let batch = run_stagger_tick(&task.id)
        .await
        .expect("only the anchor should run");
    assert_eq!(batch.records.len(), 1);
    assert_eq!(batch.records[0].account_id, anchor.id);
    assert_eq!(batch.failure_count, 1);
    assert!(codex_wakeup::load_history(false)
        .unwrap()
        .records
        .iter()
        .any(|row| row.run_id == batch.run_id && row.account_id == anchor.id));
    let current = codex_wakeup::get_task(&task.id).unwrap().unwrap();
    let p = current.stagger_progress.unwrap();
    assert_eq!(p.failure_count, 1);
    assert_eq!(p.next_account_id.as_ref(), Some(&other.id));
    assert_eq!(current.next_run_at, p.next_due_at);
    assert!(p.next_due_at.unwrap() >= now + 600);
    assert!(run_stagger_tick(&task.id).await.is_none());
    let manual = run_task_now(None, &task.id, "manual_task", None)
        .await
        .unwrap();
    assert_eq!(manual.records.len(), 1);
    assert_eq!(manual.records[0].account_id, anchor.id);
    let after_manual = codex_wakeup::get_task(&task.id).unwrap().unwrap();
    let mp = after_manual.stagger_progress.unwrap();
    assert_ne!(mp.round_id, p.round_id);
    assert_eq!(mp.completed_count, 1);
    assert_eq!(mp.next_account_id.as_ref(), Some(&other.id));
    assert!(mp.next_due_at.unwrap() >= now + 600);
    let cancelled = codex_wakeup::cancel_stagger_round(&task.id).unwrap();
    assert!(cancelled
        .tasks
        .iter()
        .find(|t| t.id == task.id)
        .unwrap()
        .stagger_progress
        .is_none());
    assert!(run_stagger_tick(&task.id).await.is_none());

    // A subsequent reset inherits the previous send's cooldown. Deleting the
    // follower must retire the queue even though the task itself survives.
    anchor.quota = Some(quota(now - 30));
    codex_account::save_account(&anchor).unwrap();
    assert!(run_stagger_tick(&task.id).await.is_none());
    let pending = codex_wakeup::get_task(&task.id).unwrap().unwrap();
    let round = pending.stagger_progress.unwrap();
    assert_eq!(round.next_account_id.as_ref(), Some(&anchor.id));
    codex_wakeup::remove_deleted_accounts_from_tasks(&[other.id])
        .await
        .unwrap();
    let pruned = codex_wakeup::get_task(&task.id).unwrap().unwrap();
    assert_eq!(pruned.account_ids, [anchor.id]);
    assert!(pruned.stagger_progress.is_none());
    let db = rusqlite::Connection::open(
        crate::modules::account::get_data_dir()
            .unwrap()
            .join("codex_wakeup_state.sqlite"),
    )
    .unwrap();
    let status: String = db
        .query_row(
            "SELECT status FROM stagger_rounds WHERE round_id=?1",
            [round.round_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(status, "cancelled");
}
