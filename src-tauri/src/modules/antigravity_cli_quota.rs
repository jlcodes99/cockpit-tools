use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::sync::Semaphore;

use crate::commands::account::cli_launch::{antigravity_cli_proxy_pairs, find_cli};
use crate::models::{Account, CreditInfo, QuotaData, TokenData};

use super::t3code_provider_bindings::antigravity_identity::{parse_identity, FORCE_PROFILE_TOKEN};

const MINIMUM_VERSION: (u32, u32, u32) = (1, 5, 22);
const OUTPUT_LIMIT: u64 = 256 * 1024;
static CLI_SLOTS: Semaphore = Semaphore::const_new(3);

const CREDITS_ARGS: [&str; 6] = [
    "-p",
    "/credits",
    "--output-format",
    "json",
    "--print-timeout",
    "10s",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum QuotaError {
    CliRequired,
    AuthRequired,
    InvalidGrant,
    VerificationRequired,
    SubscriptionRequired,
    IdentityMismatch,
    Io,
    Timeout,
    UnsupportedResponse,
    Failed,
}

impl QuotaError {
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::CliRequired => "ANTIGRAVITY_QUOTA_CLI_REQUIRED",
            Self::AuthRequired => "ANTIGRAVITY_QUOTA_AUTH_REQUIRED",
            Self::InvalidGrant => "invalid_grant",
            Self::VerificationRequired => "VALIDATION_REQUIRED",
            Self::SubscriptionRequired => "SUBSCRIPTION_REQUIRED",
            Self::IdentityMismatch => "ANTIGRAVITY_QUOTA_CLI_IDENTITY_MISMATCH",
            Self::Io => "ANTIGRAVITY_QUOTA_CLI_IO",
            Self::Timeout => "ANTIGRAVITY_QUOTA_CLI_TIMEOUT",
            Self::UnsupportedResponse => "ANTIGRAVITY_QUOTA_CLI_INVALID_RESPONSE",
            Self::Failed => "ANTIGRAVITY_QUOTA_CLI_FAILED",
        }
    }
}

pub(super) struct QuotaSnapshot {
    pub(super) quota: QuotaData,
    pub(super) renewed_token: Option<TokenData>,
}

#[derive(Deserialize)]
struct CliOutput<T> {
    status: String,
    command: Option<CliCommand<T>>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct CliCommand<T> {
    name: String,
    data: T,
}

#[derive(Deserialize)]
struct UsageData {
    groups: Vec<UsageGroup>,
}

#[derive(Deserialize)]
struct CreditsData {
    remaining_credits: u64,
}

#[derive(Deserialize)]
struct UsageGroup {
    name: String,
    description: Option<String>,
    buckets: Vec<UsageBucket>,
}

#[derive(Deserialize)]
struct UsageBucket {
    id: String,
    name: Option<String>,
    window: Option<String>,
    remaining_fraction: Option<f64>,
    reset_time: Option<String>,
    #[serde(default)]
    disabled: bool,
}

fn version_compatible(bytes: &[u8]) -> bool {
    let Ok(version) = std::str::from_utf8(bytes) else {
        return false;
    };
    let mut parts = version.trim().trim_start_matches('v').split('.');
    let version = (|| {
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        parts.next().is_none().then_some((major, minor, patch))
    })();
    version.is_some_and(|current| current >= MINIMUM_VERSION)
}

fn command_data<T: DeserializeOwned>(
    bytes: &[u8],
    stderr: &[u8],
    success: bool,
    expected: &str,
) -> Result<T, QuotaError> {
    let payload = serde_json::from_slice::<CliOutput<T>>(bytes);
    let payload = match payload {
        Ok(payload) if success && payload.status == "SUCCESS" => payload,
        other => {
            let error = other
                .ok()
                .and_then(|payload| payload.error)
                .unwrap_or_default();
            let stderr = String::from_utf8_lossy(stderr);
            let message = format!("{error}\n{stderr}").to_ascii_lowercase();
            return Err(if message.contains("invalid_grant") {
                QuotaError::InvalidGrant
            } else if message.contains("validation_required")
                || message.contains("verify your account")
            {
                QuotaError::VerificationRequired
            } else if message.contains("subscription_required")
                || message.contains("subscription required")
            {
                QuotaError::SubscriptionRequired
            } else if message.contains("authentication required")
                || message.contains("not authenticated")
            {
                QuotaError::AuthRequired
            } else if success {
                QuotaError::UnsupportedResponse
            } else {
                QuotaError::Failed
            });
        }
    };
    payload
        .command
        .filter(|command| command.name.trim_start_matches('/') == expected)
        .map(|command| command.data)
        .ok_or(QuotaError::UnsupportedResponse)
}

fn normalize_usage(bytes: &[u8], stderr: &[u8], success: bool) -> Result<QuotaData, QuotaError> {
    let data: UsageData = command_data(bytes, stderr, success, "usage")?;
    let groups: Vec<_> = data
        .groups
        .into_iter()
        .filter_map(|group| {
            let buckets: Vec<_> = group
                .buckets
                .into_iter()
                .filter_map(|bucket| {
                    let fraction = bucket
                        .remaining_fraction
                        .filter(|v| (0.0..=1.0).contains(v))?;
                    if bucket.disabled || bucket.id.trim().is_empty() {
                        return None;
                    }
                    Some(json!({
                        "bucketId": bucket.id,
                        "displayName": bucket.name,
                        "window": bucket.window,
                        "remainingFraction": fraction,
                        "resetTime": bucket.reset_time,
                    }))
                })
                .collect();
            (!buckets.is_empty()).then(|| {
                json!({
                    "displayName": group.name,
                    "description": group.description,
                    "buckets": buckets,
                })
            })
        })
        .collect();
    if groups.is_empty() {
        return Err(QuotaError::UnsupportedResponse);
    }
    let summary = json!({"groups": groups});
    super::quota::quota_data_from_composer_snapshot(Some(&summary), None)
        .map(|snapshot| snapshot.quota)
        .ok_or(QuotaError::UnsupportedResponse)
}

fn cli_profile(home: &Path) -> PathBuf {
    home.join(".gemini").join("antigravity-cli")
}

fn write_account_profile(root: &Path, account: &Account) -> Result<(), QuotaError> {
    let profile = cli_profile(root);
    let payload = super::antigravity_credential::build_antigravity_credential_payload(account)
        .map_err(|_| QuotaError::Io)?;
    let mut payload: Value = serde_json::from_str(&payload).map_err(|_| QuotaError::Io)?;
    payload["id_token_email"] = json!(account.email);
    fs::create_dir_all(&profile).map_err(|_| QuotaError::Io)?;
    let mut file = tempfile::NamedTempFile::new_in(&profile).map_err(|_| QuotaError::Io)?;
    file.write_all(payload.to_string().as_bytes())
        .map_err(|_| QuotaError::Io)?;
    file.persist(profile.join("antigravity-oauth-token"))
        .map_err(|_| QuotaError::Io)?;
    Ok(())
}

fn verify_profile(path: &Path, email: &str) -> Result<(), QuotaError> {
    let mut log = Vec::new();
    File::open(path.join("cli.log"))
        .and_then(|file| file.take(OUTPUT_LIMIT).read_to_end(&mut log))
        .map_err(|_| QuotaError::IdentityMismatch)?;
    let identity =
        parse_identity(&String::from_utf8_lossy(&log)).ok_or(QuotaError::IdentityMismatch)?;
    if identity.uses_file_storage && identity.email.eq_ignore_ascii_case(email.trim()) {
        Ok(())
    } else {
        Err(QuotaError::IdentityMismatch)
    }
}

fn read_renewed_token(path: &Path, stored: &TokenData) -> Option<TokenData> {
    let file = File::open(path.join("antigravity-oauth-token")).ok()?;
    let payload: Value = serde_json::from_reader(file.take(OUTPUT_LIMIT)).ok()?;
    let token = payload.get("token")?;
    let expiry = chrono::DateTime::parse_from_rfc3339(token.get("expiry")?.as_str()?)
        .ok()?
        .timestamp();
    let access = token.get("access_token")?.as_str()?.trim();
    let refresh = token.get("refresh_token")?.as_str()?.trim();
    let now = chrono::Utc::now().timestamp();
    if expiry <= now || access.is_empty() || refresh.is_empty() {
        return None;
    }
    let mut renewed = stored.clone();
    renewed.access_token = access.to_owned();
    renewed.refresh_token = refresh.to_owned();
    renewed.expiry_timestamp = expiry;
    renewed.expires_in = expiry - now;
    if let Some(id_token) = payload
        .get("id_token")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
    {
        renewed.id_token = Some(id_token.to_owned());
    }
    (renewed.access_token != stored.access_token
        || renewed.refresh_token != stored.refresh_token
        || renewed.expiry_timestamp != stored.expiry_timestamp
        || renewed.id_token != stored.id_token)
        .then_some(renewed)
}

fn command(binary: &Path, home: &Path) -> Result<Command, QuotaError> {
    let mut command = super::antigravity_background::command(binary).map_err(|_| QuotaError::Io)?;
    command
        .current_dir(home)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("GEMINI_HOME", home.join(".gemini"))
        .env(FORCE_PROFILE_TOKEN, "1")
        .env("AGY_CLI_NONINTERACTIVE_HEADLESS", "1")
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .env_remove("GEMINI_API_KEY")
        .env_remove("GOOGLE_API_KEY")
        .env_remove("GOOGLE_APPLICATION_CREDENTIALS")
        .env_remove("AGY_ADC_AUTH")
        .env_remove("GOOGLE_GEMINI_BASE_URL")
        .env_remove("CLOUD_CODE_URL")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    Ok(command)
}

async fn read_output(pipe: impl AsyncRead + Unpin) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    pipe.take(OUTPUT_LIMIT + 1).read_to_end(&mut bytes).await?;
    if bytes.len() as u64 > OUTPUT_LIMIT {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "CLI output too large",
        ));
    }
    Ok(bytes)
}

async fn run(
    command: &mut Command,
    timeout: Duration,
) -> Result<(ExitStatus, Vec<u8>, Vec<u8>), QuotaError> {
    let mut child = command.spawn().map_err(|_| QuotaError::Io)?;
    let stdout = child.stdout.take().ok_or(QuotaError::Io)?;
    let stderr = child.stderr.take().ok_or(QuotaError::Io)?;
    tokio::time::timeout(timeout, async {
        tokio::try_join!(child.wait(), read_output(stdout), read_output(stderr))
    })
    .await
    .map_err(|_| QuotaError::Timeout)?
    .map_err(|_| QuotaError::Io)
}

pub(super) async fn fetch(
    account: &Account,
    launch_proxy: &super::antigravity_proxy::LaunchProxy,
) -> Result<QuotaSnapshot, QuotaError> {
    let _permit = CLI_SLOTS.acquire().await.map_err(|_| QuotaError::Io)?;
    let binary = tokio::task::spawn_blocking(find_cli)
        .await
        .map_err(|_| QuotaError::Io)?
        .ok_or(QuotaError::CliRequired)?;
    let home = tokio::task::spawn_blocking(tempfile::tempdir)
        .await
        .map_err(|_| QuotaError::Io)?
        .map_err(|_| QuotaError::Io)?;
    let (status, version, _) = run(
        command(&binary, home.path())?.arg("--version"),
        Duration::from_secs(4),
    )
    .await?;
    if !status.success() || !version_compatible(&version) {
        return Err(QuotaError::CliRequired);
    }
    if account.pending_oauth || account.token.refresh_token.trim().is_empty() {
        return Err(QuotaError::AuthRequired);
    }
    let base = home.path().to_owned();
    let snapshot_account = account.clone();
    tokio::task::spawn_blocking(move || write_account_profile(&base, &snapshot_account))
        .await
        .map_err(|_| QuotaError::Io)??;

    let proxy = antigravity_cli_proxy_pairs(launch_proxy);
    let mut usage = command(&binary, home.path())?;
    usage
        .args(["usage", "--json"])
        .envs(proxy.iter().flatten().cloned());
    let (status, stdout, stderr) = run(&mut usage, Duration::from_secs(30)).await?;
    let mut quota = normalize_usage(&stdout, &stderr, status.success())?;
    let email = account.email.clone();
    let profile = cli_profile(home.path());
    let stored = account.token.clone();
    let renewed_token = tokio::task::spawn_blocking(move || {
        verify_profile(&profile, &email)?;
        Ok::<_, QuotaError>(read_renewed_token(&profile, &stored))
    })
    .await
    .map_err(|_| QuotaError::Io)??;

    let balance = async {
        let mut credits = command(&binary, home.path())?;
        credits.args(CREDITS_ARGS).envs(proxy.into_iter().flatten());
        let (status, stdout, stderr) = run(&mut credits, Duration::from_secs(12)).await?;
        let balance = command_data::<CreditsData>(&stdout, &stderr, status.success(), "credits")?;
        let profile = cli_profile(home.path());
        let email = account.email.clone();
        tokio::task::spawn_blocking(move || verify_profile(&profile, &email))
            .await
            .map_err(|_| QuotaError::Io)??;
        Ok::<_, QuotaError>(balance)
    }
    .await;
    match balance {
        Ok(balance) => quota.credits.push(CreditInfo {
            credit_type: "AI_CREDITS".into(),
            credit_amount: Some(balance.remaining_credits.to_string()),
            minimum_credit_amount_for_usage: None,
        }),
        Err(error) => super::logger::log_info(&format!(
            "Antigravity CLI credits unavailable: account_id={}, reason={}",
            account.id,
            error.code()
        )),
    }
    Ok(QuotaSnapshot {
        quota,
        renewed_token,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_command_disables_cli_auto_update() {
        let command = command(Path::new("agy"), Path::new("quota-profile")).unwrap();
        let value = command
            .as_std()
            .get_envs()
            .find(|(key, _)| *key == "AGY_CLI_DISABLE_AUTO_UPDATE")
            .and_then(|(_, value)| value);
        assert_eq!(value, Some(std::ffi::OsStr::new("true")));
    }

    #[test]
    fn parses_the_cli_command_and_ignores_unknown_or_disabled_buckets() {
        let payload = json!({
            "status": "SUCCESS",
            "command": {"name": "usage", "data": {"groups": [{"name": "Gemini", "buckets": [
                {"id": "gemini-5h", "name": "Gemini 5h", "window": "5h", "remaining_fraction": 0.724,
                 "reset_time": "2026-12-03T20:00:00Z"},
                {"id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.0},
                {"id": "unavailable-5h", "window": "5h", "disabled": true, "remaining_fraction": 0.0},
                {"id": "unknown-5h", "window": "5h"}
            ]}]}}
        });
        let quota = normalize_usage(payload.to_string().as_bytes(), b"", true).unwrap();
        let windows = &quota.quota_summary_groups.as_ref().unwrap()[0].windows;
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].percentage, 72);
        assert_eq!(windows[0].reset_time, "2026-12-03T20:00:00Z");
        assert_eq!(windows[1].summary_exhausted, Some(true));
    }

    #[test]
    fn requires_the_usage_command_and_a_compatible_cli() {
        assert!(version_compatible(b"1.5.22\n"));
        assert!(version_compatible(b"2.0.0"));
        assert!(!version_compatible(b"1.5.21"));
        assert!(matches!(
            normalize_usage(br#"{"status":"SUCCESS","response":"text"}"#, b"", true),
            Err(QuotaError::UnsupportedResponse)
        ));
        assert!(matches!(
            normalize_usage(b"", b"authentication required", false),
            Err(QuotaError::AuthRequired)
        ));
    }

    #[test]
    fn only_accepts_the_expected_identity_in_file_storage() {
        let profile = tempfile::tempdir().unwrap();
        let log = profile.path().join("cli.log");
        let auth = "server_oauth.go:42 applyAuthResult: email=quota@example.invalid\n";
        fs::write(&log, auth).unwrap();
        assert_eq!(
            verify_profile(profile.path(), "quota@example.invalid"),
            Err(QuotaError::IdentityMismatch)
        );
        fs::write(
            &log,
            format!("composite_token_storage.go:42 Using file-based token storage\n{auth}"),
        )
        .unwrap();
        assert!(verify_profile(profile.path(), "QUOTA@example.invalid").is_ok());
        assert_eq!(
            verify_profile(profile.path(), "other@example.invalid"),
            Err(QuotaError::IdentityMismatch)
        );
    }

    #[test]
    fn preserves_an_official_zero_credits_balance() {
        let reply =
            br#"{"status":"SUCCESS","command":{"name":"credits","data":{"remaining_credits":0}}}"#;
        assert_eq!(
            command_data::<CreditsData>(reply, b"", true, "credits")
                .unwrap()
                .remaining_credits,
            0
        );
        assert!(command_data::<CreditsData>(reply, b"", true, "usage").is_err());
    }
}
