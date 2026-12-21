// agy usage has no subscription field. Its documented statusLine reports
// plan_tier after interactive startup, without submitting a model prompt.
use super::{load_account, lock_account_index, same_oauth_credentials, save_account, Account};
use crate::modules::{antigravity_background as background, antigravity_cli_quota, logger};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    io,
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tauri::Emitter;
use tokio::{
    process::Command,
    sync::Semaphore,
    time::{sleep, timeout},
};

static PENDING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
static SLOT: Semaphore = Semaphore::const_new(1);

fn due(account: &Account, now: i64) -> bool {
    account.quota.is_some()
        && account
            .agy_plan_checked_at
            .is_none_or(|last| now.saturating_sub(last) >= 86400)
}

pub(super) fn schedule(account: &Account) {
    let Some(app) = crate::get_app_handle() else {
        return;
    };
    if !due(account, chrono::Utc::now().timestamp())
        || !PENDING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(account.id.clone())
    {
        return;
    }
    let id = account.id.clone();
    tauri::async_runtime::spawn(async move {
        let Ok(_slot) = SLOT.acquire().await else {
            return;
        };
        match refresh(id.clone()).await {
            Ok(true) => {
                let _ = app.emit(
                    "accounts:changed",
                    serde_json::json!({"platformId":"antigravity","reason":"agy-plan"}),
                );
            }
            Ok(false) => {}
            Err(reason) => logger::log_warn(&format!("[agy] Plan check: {reason}")),
        }
        PENDING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
    });
}

async fn refresh(id: String) -> Result<bool, String> {
    let account = tokio::task::spawn_blocking(move || load_account(&id))
        .await
        .map_err(|e| e.to_string())??;
    if !due(&account, chrono::Utc::now().timestamp()) {
        return Ok(false);
    }
    let tier = timeout(Duration::from_secs(20), probe(account.clone()))
        .await
        .map_err(|_| "statusLine timeout")??;
    tokio::task::spawn_blocking(move || {
        let _lock = lock_account_index()?;
        let mut latest = load_account(&account.id)?;
        if !apply_plan(&mut latest, &account, tier, chrono::Utc::now().timestamp()) {
            return Ok(false);
        }
        save_account(&latest)?;
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn apply_plan(latest: &mut Account, queried: &Account, tier: String, now: i64) -> bool {
    if latest.storage_generation != queried.storage_generation
        || latest.created_at != queried.created_at
        || latest.id != queried.id
        || !latest.email.eq_ignore_ascii_case(&queried.email)
        || !same_oauth_credentials(&latest.token, &queried.token)
        || !due(latest, now)
    {
        return false;
    }
    let Some(quota) = latest.quota.as_mut() else {
        return false;
    };
    if quota.subscription_tier.as_deref() != Some(&tier) {
        quota.tier_id = None;
        quota.subscription_tier = Some(tier);
    }
    latest.agy_plan_checked_at = Some(now);
    true
}

async fn probe(account: Account) -> Result<String, String> {
    let identity = format!(
        "{:x}",
        Sha256::digest(account.email.trim().to_ascii_lowercase())
    );
    let (home, mut command) = antigravity_cli_quota::profile_command(account).await?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(unix)]
    let hook = r#""$COCKPIT_PLAN_HOST" --antigravity-plan-status"#;
    #[cfg(windows)]
    let hook = {
        // agy does not expand %VAR% here. Resolve the bundled host by name
        // so a space in its installation directory never splits the command.
        let directory = exe.parent().ok_or("missing host directory")?;
        let mut path = directory.as_os_str().to_os_string();
        path.push(";");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        command.env("PATH", path);
        "cockpit-tools.exe --antigravity-plan-status"
    };
    let settings =
        serde_json::json!({"statusLine":{"type":"command","command":hook,"enabled":true}});
    command
        .env_remove("AGY_CLI_NONINTERACTIVE_HEADLESS")
        .env("COCKPIT_PLAN_HOST", exe)
        .env("COCKPIT_PLAN_ID", identity)
        .env("TERM", "xterm-256color")
        .arg("--settings")
        .arg(settings.to_string())
        .arg("--no-server");
    let result = home.path().join("cockpit-plan.json");
    let _child = terminal(command).await.map_err(|e| e.to_string())?;
    loop {
        sleep(Duration::from_millis(250)).await;
        match tokio::fs::read(&result).await {
            Ok(data) => {
                if let Ok(tier) = serde_json::from_slice::<String>(&data) {
                    return Ok(tier);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
}

#[cfg(unix)]
async fn terminal(mut command: Command) -> io::Result<background::ProbeChild> {
    use std::{fs::File, os::fd::FromRawFd};
    let (mut master, mut slave) = (-1, -1);
    let mut size = libc::winsize {
        ws_row: 40,
        ws_col: 134,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: openpty initializes two owned descriptors on success. Only the
    // three duplicated stdio streams should survive exec in the CLI.
    let (mut master, slave) = unsafe {
        if libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        ) != 0
        {
            return Err(io::Error::last_os_error());
        }
        let files = (File::from_raw_fd(master), File::from_raw_fd(slave));
        for fd in [master, slave] {
            if libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        files
    };
    let child = command
        .stdin(slave.try_clone()?)
        .stdout(slave.try_clone()?)
        .stderr(slave)
        .kill_on_drop(true)
        .spawn()?;
    tokio::task::spawn_blocking(move || {
        let _ = io::copy(&mut master, &mut io::sink());
    });
    Ok(background::ProbeChild::new(child))
}

#[cfg(windows)]
async fn terminal(mut command: Command) -> io::Result<background::Child> {
    command.env("COCKPIT_PLAN_TERMINAL", "1");
    let mut child = background::spawn(command, background::Input::Piped).await?;
    if let Some(mut output) = child.stdout.take() {
        tokio::spawn(async move {
            let _ = tokio::io::copy(&mut output, &mut tokio::io::sink()).await;
        });
    }
    Ok(child)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{QuotaData, TokenData};
    #[test]
    fn antigravity_plan_preserves_fresh_quota_and_rejects_replaced_login() {
        let mut token = TokenData::new("a".into(), "r".into(), 3600, None, None, None);
        token.oauth_client_key = Some(crate::modules::oauth::UNIFIED_OAUTH_CLIENT_KEY.into());
        let mut a = Account::new("id".into(), "one@example.org".into(), token);
        a.quota = Some(QuotaData::new());
        let mut latest = a.clone();
        latest.quota.as_mut().unwrap().last_updated = 123;
        assert!(apply_plan(&mut latest, &a, "Pro".into(), 100));
        assert_eq!(latest.quota.as_ref().unwrap().last_updated, 123);
        assert!(!due(&latest, 86499));
        assert!(due(&latest, 86500));
        latest.storage_generation = None;
        assert!(!apply_plan(&mut latest, &a, "Ultra".into(), 86500));
        latest.storage_generation = a.storage_generation.clone();
        latest.token.refresh_token = "new".into();
        assert!(!apply_plan(&mut latest, &a, "Ultra".into(), 86500));
        assert_eq!(
            latest.quota.unwrap().subscription_tier.as_deref(),
            Some("Pro")
        );
    }
}
