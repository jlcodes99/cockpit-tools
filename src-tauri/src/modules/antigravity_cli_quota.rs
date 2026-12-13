use std::collections::HashMap;
use std::fs::{self, File};
use std::future::Future;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::{watch, Semaphore};
use uuid::Uuid;

use crate::commands::account::cli_launch::{antigravity_cli_proxy_pairs, find_cli};
use crate::models::account::{AgyCliDiagnostic, AgyProxySource, AgyQuotaError};
use crate::models::{Account, CreditInfo, QuotaData, TokenData};

use super::antigravity_background::{Command, Stdio};
use super::antigravity_proxy::LaunchProxy;
use super::t3code_provider_bindings::antigravity_identity::{parse_identity, FORCE_PROFILE_TOKEN};

pub(crate) const MINIMUM_VERSION: (u32, u32, u32) = (1, 5, 22);
const OUTPUT_LIMIT: u64 = 256 * 1024;
const INSTALLATION_ID_FILE: &str = "installation_id";
const REGION_REJECTION: &str = "your current account is not eligible for antigravity, because it is not currently available in your location";
static CLI_SLOTS: Semaphore = Semaphore::const_new(3);
static CLI_VERSION_CACHE: LazyLock<CliVersionCache> = LazyLock::new(CliVersionCache::default);
static OAUTH_SECRET_PATTERN: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"ya29\.[A-Za-z0-9._-]+|1//[A-Za-z0-9._/-]+|eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+")
        .expect("valid OAuth diagnostic redaction pattern")
});

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CliBinaryStamp {
    path: PathBuf,
    canonical_path: Option<PathBuf>,
    len: u64,
    modified: SystemTime,
}

impl CliBinaryStamp {
    fn for_binary(binary: &Path) -> Option<Self> {
        // A batch launcher can delegate to a CLI installed at a different
        // path. The launcher's metadata cannot invalidate that CLI's version.
        if cfg!(windows)
            && binary.extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat")
            })
        {
            return None;
        }
        let meta = fs::metadata(binary).ok()?;
        let modified = meta.modified().ok()?;
        Some(Self {
            path: binary.to_path_buf(),
            canonical_path: fs::canonicalize(binary).ok(),
            len: meta.len(),
            modified,
        })
    }
}

#[derive(Default)]
struct CliVersionCacheState {
    versions: HashMap<CliBinaryStamp, String>,
    in_flight: HashMap<CliBinaryStamp, watch::Receiver<bool>>,
}

#[derive(Default)]
struct CliVersionCache {
    state: Mutex<CliVersionCacheState>,
}

struct InFlightVersionProbeGuard<'a> {
    cache: &'a CliVersionCache,
    stamp: CliBinaryStamp,
    tx: watch::Sender<bool>,
    active: bool,
}

impl<'a> InFlightVersionProbeGuard<'a> {
    fn finish_success(mut self, version: String) {
        let mut state = self
            .cache
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state
            .versions
            .retain(|existing, _| existing.path != self.stamp.path);
        state.versions.insert(self.stamp.clone(), version);
        state.in_flight.remove(&self.stamp);
        self.active = false;
        drop(state);
        let _ = self.tx.send(true);
    }
}

impl Drop for InFlightVersionProbeGuard<'_> {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        let mut state = self
            .cache
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.in_flight.remove(&self.stamp);
        drop(state);
        let _ = self.tx.send(true);
    }
}

impl CliVersionCache {
    async fn resolve_with<F, Fut>(
        &self,
        stamp: Option<CliBinaryStamp>,
        probe: F,
    ) -> Result<String, AgyQuotaError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<String, AgyQuotaError>>,
    {
        let Some(stamp) = stamp else {
            return probe().await;
        };

        let guard = loop {
            let waiter = {
                let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
                if let Some(version) = state.versions.get(&stamp) {
                    return Ok(version.clone());
                }
                if let Some(rx) = state.in_flight.get(&stamp) {
                    Some(rx.clone())
                } else {
                    let (tx, rx) = watch::channel(false);
                    state.in_flight.insert(stamp.clone(), rx);
                    break InFlightVersionProbeGuard {
                        cache: self,
                        stamp,
                        tx,
                        active: true,
                    };
                }
            };

            if let Some(mut rx) = waiter {
                let _ = rx.wait_for(|done| *done).await;
            }
        };

        let version = probe().await?;
        guard.finish_success(version.clone());
        Ok(version)
    }
}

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
    CliOutdated,
    AuthRequired,
    InvalidGrant,
    VerificationRequired,
    SubscriptionRequired,
    RegionIneligible,
    IdentityMismatch,
    Io,
    Timeout,
    UserinfoConnectionClosed,
    UnsupportedResponse,
    Failed,
}

impl QuotaError {
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::CliRequired => "ANTIGRAVITY_QUOTA_CLI_REQUIRED",
            Self::CliOutdated => "ANTIGRAVITY_QUOTA_CLI_OUTDATED",
            Self::AuthRequired => "ANTIGRAVITY_QUOTA_AUTH_REQUIRED",
            Self::InvalidGrant => "invalid_grant",
            Self::VerificationRequired => "VALIDATION_REQUIRED",
            Self::SubscriptionRequired => "SUBSCRIPTION_REQUIRED",
            Self::RegionIneligible => "ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE",
            Self::IdentityMismatch => "ANTIGRAVITY_QUOTA_CLI_IDENTITY_MISMATCH",
            Self::Io => "ANTIGRAVITY_QUOTA_CLI_IO",
            Self::Timeout => "ANTIGRAVITY_QUOTA_CLI_TIMEOUT",
            Self::UserinfoConnectionClosed => "ANTIGRAVITY_QUOTA_CLI_USERINFO_CONNECTION_CLOSED",
            Self::UnsupportedResponse => "ANTIGRAVITY_QUOTA_CLI_INVALID_RESPONSE",
            Self::Failed => "ANTIGRAVITY_QUOTA_CLI_FAILED",
        }
    }
}

impl From<QuotaError> for AgyQuotaError {
    fn from(kind: QuotaError) -> Self {
        Self {
            reason: kind.code().to_owned(),
            detail: None,
            exit_code: None,
            cli: None,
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

pub(crate) fn parse_cli_version(bytes: &[u8]) -> Option<(String, (u32, u32, u32))> {
    let raw = std::str::from_utf8(bytes).ok()?;
    let trimmed = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?
        .trim_start_matches("agy ")
        .trim_start_matches('v')
        .trim();
    let core = trimmed.split(['-', '+', ' ']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((format!("{major}.{minor}.{patch}"), (major, minor, patch)))
}

pub(crate) fn version_compatible(bytes: &[u8]) -> bool {
    parse_cli_version(bytes).is_some_and(|(_, current)| current >= MINIMUM_VERSION)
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
            } else if message.contains(REGION_REJECTION) {
                QuotaError::RegionIneligible
            } else if message.contains("authentication required")
                || message.contains("not authenticated")
                || message.contains("you are not logged into antigravity")
            {
                QuotaError::AuthRequired
            } else if !success && message.lines().any(|line| {
                line.contains("https://www.googleapis.com/oauth2/v2/userinfo")
                    && line.trim_end().ends_with(": eof")
            }) {
                QuotaError::UserinfoConnectionClosed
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

fn command_failure(
    kind: QuotaError,
    exit_code: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
    token: &TokenData,
    proxy_url: Option<&str>,
) -> AgyQuotaError {
    let stderr = String::from_utf8_lossy(stderr);
    let payload = serde_json::from_slice::<CliOutput<Value>>(stdout).ok();
    let mut lines = stderr.lines().rev().map(str::trim);
    let region_detail = (kind == QuotaError::RegionIneligible)
        .then(|| {
            lines
                .clone()
                .find(|line| line.to_ascii_lowercase().contains(REGION_REJECTION))
        })
        .flatten();
    let detail = region_detail
        .or_else(|| {
            lines
                .clone()
                .find(|line| line.starts_with("Error:") || line.starts_with("AGY_ERROR:"))
        })
        .or_else(|| payload.as_ref()?.error.as_deref())
        .or_else(|| lines.find(|line| !line.is_empty()))
        .map(|detail| {
            let mut safe = detail.to_owned();
            for secret in [
                Some(token.access_token.as_str()),
                Some(token.refresh_token.as_str()),
                token.id_token.as_deref(),
                proxy_url,
            ]
            .into_iter()
            .flatten()
            .filter(|secret| !secret.is_empty())
            {
                safe = safe.replace(secret, "[REDACTED]");
            }
            OAUTH_SECRET_PATTERN
                .replace_all(&safe, "[REDACTED]")
                .chars()
                .take(1200)
                .collect()
        });
    AgyQuotaError {
        reason: kind.code().to_owned(),
        detail,
        exit_code,
        cli: None,
    }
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

pub(super) async fn fill_missing_subscription_tier(
    quota: &mut QuotaData,
    read_tier: impl std::future::Future<Output = Result<Option<String>, String>>,
) -> Result<(), String> {
    if quota.subscription_tier.as_deref().map(str::trim).is_some_and(|tier| {
        !tier.is_empty() && !tier.eq_ignore_ascii_case("unknown")
    }) {
        return Ok(());
    }
    quota.subscription_tier = read_tier.await?;
    Ok(())
}

fn cli_profile(home: &Path) -> PathBuf {
    home.join(".gemini").join("antigravity-cli")
}

fn create_profile_home() -> io::Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("cockpit-agy-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{CStr, OsStr};
        use std::os::unix::ffi::OsStrExt;

        // Finder and terminal launchers may hand us a session TMPDIR that is
        // removed while Cockpit keeps running. Use macOS's per-user temp root.
        let mut path = [0_u8; libc::PATH_MAX as usize];
        let len = unsafe {
            libc::confstr(
                libc::_CS_DARWIN_USER_TEMP_DIR,
                path.as_mut_ptr().cast(),
                path.len(),
            )
        };
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        let path = path
            .get(..len)
            .and_then(|bytes| CStr::from_bytes_with_nul(bytes).ok())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid macOS temporary directory",
                )
            })?;
        builder.tempdir_in(Path::new(OsStr::from_bytes(path.to_bytes())))
    }
    #[cfg(not(target_os = "macos"))]
    builder.tempdir()
}

fn read_installation_id(path: &Path) -> io::Result<Uuid> {
    let mut content = String::new();
    // A hyphenated UUID is 36 bytes. Read at most one extra byte to reject trailing data.
    File::open(path)?.take(37).read_to_string(&mut content)?;
    Uuid::parse_str(&content).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn account_installation_id(data_dir: &Path, account_id: &str) -> io::Result<Uuid> {
    let directory = data_dir.join("antigravity_cli_quota_installations");
    let filename = format!("{:x}", Sha256::digest(account_id.as_bytes()));
    let path = directory.join(filename);
    match read_installation_id(&path) {
        Ok(id) => return Ok(id),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }

    fs::create_dir_all(&directory)?;
    let id = Uuid::new_v4();
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    write!(file, "{id}")?;
    file.as_file().sync_all()?;
    match file.persist_noclobber(&path) {
        Ok(_) => Ok(id),
        // Concurrent refreshes for the same account must use the first published ID.
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            read_installation_id(&path)
        }
        Err(error) => Err(error.error),
    }
}

fn write_account_profile(
    root: &Path,
    data_dir: &Path,
    account: &Account,
) -> Result<(), QuotaError> {
    let profile = cli_profile(root);
    let payload = super::antigravity_credential::build_antigravity_credential_payload(account)
        .map_err(|_| QuotaError::Io)?;
    let mut payload: Value = serde_json::from_str(&payload).map_err(|_| QuotaError::Io)?;
    payload["id_token_email"] = json!(account.email);
    fs::create_dir_all(&profile).map_err(|_| QuotaError::Io)?;
    // Keep the CLI installation stable without persisting credentials, logs, or CLI caches.
    let installation_id =
        account_installation_id(data_dir, &account.id).map_err(|_| QuotaError::Io)?;
    fs::write(
        profile.join(INSTALLATION_ID_FILE),
        installation_id.to_string(),
    )
    .map_err(|_| QuotaError::Io)?;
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
        .env("TMPDIR", home)
        .env("TMP", home)
        .env("TEMP", home)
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
    tokio::time::timeout(timeout, async {
        let mut child = super::antigravity_background::spawn(command)
            .await
            .map_err(|_| QuotaError::Io)?;
        let stdout = child.stdout.take().ok_or(QuotaError::Io)?;
        let stderr = child.stderr.take().ok_or(QuotaError::Io)?;
        tokio::try_join!(child.wait(), read_output(stdout), read_output(stderr))
            .map_err(|_| QuotaError::Io)
    })
    .await
    .map_err(|_| QuotaError::Timeout)?
}

pub(super) async fn fetch(
    account: &Account,
    launch_proxy: &LaunchProxy,
) -> Result<QuotaSnapshot, AgyQuotaError> {
    let _permit = CLI_SLOTS.acquire().await.map_err(|_| QuotaError::Io)?;
    let binary = tokio::task::spawn_blocking(find_cli)
        .await
        .map_err(|_| QuotaError::Io)?
        .ok_or(QuotaError::CliRequired)?;
    let proxy = antigravity_cli_proxy_pairs(launch_proxy);
    let mut diagnostic = AgyCliDiagnostic {
        path: Some(binary.to_string_lossy().into_owned()),
        version: None,
        proxy_source: match launch_proxy {
            LaunchProxy::Entry(_) | LaunchProxy::Legacy(_) => AgyProxySource::Account,
            LaunchProxy::Direct => AgyProxySource::Direct,
            LaunchProxy::Follow if proxy.is_some() => AgyProxySource::Cockpit,
            LaunchProxy::Follow => AgyProxySource::Inherited,
        },
    };
    fetch_with_cli(account, &binary, proxy, &mut diagnostic.version)
        .await
        .map_err(|mut error| {
            error.cli = Some(diagnostic);
            error
        })
}

async fn probe_cli_version(
    binary: &Path,
    home: &Path,
    token: &TokenData,
    cli_version: &mut Option<String>,
) -> Result<String, AgyQuotaError> {
    let (status, version, stderr) = run(
        command(binary, home)?.arg("--version"),
        Duration::from_secs(4),
    )
    .await?;
    let parsed = parse_cli_version(&version);
    *cli_version = parsed.as_ref().map(|(version, _)| version.clone());
    if !status.success() {
        return Err(command_failure(
            QuotaError::Io,
            status.code(),
            &version,
            &stderr,
            token,
            None,
        ));
    }
    if !version_compatible(&version) {
        return Err(QuotaError::CliOutdated.into());
    }
    parsed
        .map(|(version_text, _)| version_text)
        .ok_or_else(|| QuotaError::CliOutdated.into())
}

async fn fetch_with_cli(
    account: &Account,
    binary: &Path,
    proxy: Option<Vec<(String, String)>>,
    cli_version: &mut Option<String>,
) -> Result<QuotaSnapshot, AgyQuotaError> {
    let home = tokio::task::spawn_blocking(create_profile_home)
        .await
        .map_err(|_| QuotaError::Io)?
        .map_err(|error| AgyQuotaError {
            detail: Some(error.to_string()),
            ..QuotaError::Io.into()
        })?;
    let binary_for_stamp = binary.to_path_buf();
    let stamp = tokio::task::spawn_blocking(move || CliBinaryStamp::for_binary(&binary_for_stamp))
        .await
        .ok()
        .flatten();
    let resolved_version = CLI_VERSION_CACHE
        .resolve_with(stamp, || {
            probe_cli_version(binary, home.path(), &account.token, cli_version)
        })
        .await?;
    *cli_version = Some(resolved_version);
    if account.pending_oauth || account.token.refresh_token.trim().is_empty() {
        return Err(QuotaError::AuthRequired.into());
    }
    let base = home.path().to_owned();
    let snapshot_account = account.clone();
    tokio::task::spawn_blocking(move || {
        let data_dir = super::account::get_data_dir().map_err(|_| QuotaError::Io)?;
        write_account_profile(&base, &data_dir, &snapshot_account)
    })
    .await
    .map_err(|_| QuotaError::Io)??;

    let applied_proxy = proxy
        .iter()
        .flatten()
        .find_map(|(name, value)| (name == "https_proxy").then_some(value.as_str()));
    let mut usage = command(binary, home.path())?;
    usage
        .args(["usage", "--json"])
        .envs(proxy.iter().flatten().cloned());
    let (status, stdout, stderr) = run(&mut usage, Duration::from_secs(30)).await?;
    let mut quota = normalize_usage(&stdout, &stderr, status.success()).map_err(|kind| {
        command_failure(
            kind,
            status.code(),
            &stdout,
            &stderr,
            &account.token,
            applied_proxy,
        )
    })?;
    quota.queried_with_agy = Some(true);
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
        let mut credits = command(binary, home.path())?;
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
    fn quota_command_uses_its_own_temp_directory() {
        let home = Path::new("quota-profile");
        let command = command(Path::new("agy"), home).unwrap();
        let env: std::collections::HashMap<_, _> = command.as_std().get_envs().collect();
        for key in ["TMPDIR", "TMP", "TEMP"] {
            assert_eq!(
                env.get(std::ffi::OsStr::new(key)),
                Some(&Some(home.as_os_str()))
            );
        }
    }

    #[test]
    fn quota_profile_reuses_its_accounts_installation_id_across_temporary_homes() {
        let state = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let mut account = Account::new(
            "fixture-account".into(),
            "quota@example.invalid".into(),
            TokenData::new(
                "fixture-access".into(),
                "fixture-refresh".into(),
                3600,
                None,
                None,
                None,
            ),
        );
        write_account_profile(home.path(), state.path(), &account).unwrap();
        let first =
            read_installation_id(&cli_profile(home.path()).join(INSTALLATION_ID_FILE)).unwrap();
        let old_home = home.path().to_owned();
        drop(home);
        assert!(!old_home.exists());

        let next_home = tempfile::tempdir().unwrap();
        account.token.access_token = "renewed-access".into();
        write_account_profile(next_home.path(), state.path(), &account).unwrap();
        assert_eq!(
            read_installation_id(&cli_profile(next_home.path()).join(INSTALLATION_ID_FILE))
                .unwrap(),
            first
        );

        let other_home = tempfile::tempdir().unwrap();
        account.id = "another-account".into();
        write_account_profile(other_home.path(), state.path(), &account).unwrap();
        let other =
            read_installation_id(&cli_profile(other_home.path()).join(INSTALLATION_ID_FILE))
                .unwrap();
        assert_ne!(other, first);

        let mut stored: Vec<_> =
            fs::read_dir(state.path().join("antigravity_cli_quota_installations"))
                .unwrap()
                .map(|entry| read_installation_id(&entry.unwrap().path()).unwrap())
                .collect();
        stored.sort_unstable();
        let mut expected = [first, other];
        expected.sort_unstable();
        assert_eq!(stored, expected);
    }

    #[test]
    fn concurrent_quota_refreshes_share_one_installation_id_for_the_same_account() {
        let state = tempfile::tempdir().unwrap();
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|threads| {
            let read_id = || {
                barrier.wait();
                account_installation_id(state.path(), "fixture-account").unwrap()
            };
            let first = threads.spawn(read_id);
            let second = threads.spawn(read_id);
            assert_eq!(first.join().unwrap(), second.join().unwrap());
        });
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn quota_profile_survives_deleted_inherited_tmpdir() {
        const PROBE: &str = "COCKPIT_TEST_AGY_MISSING_TMPDIR";
        if std::env::var_os(PROBE).is_some() {
            let missing_dir = std::env::temp_dir();
            assert!(!missing_dir.exists());
            let home = create_profile_home().unwrap();
            assert!(home.path().is_dir());
            assert!(!home.path().starts_with(&missing_dir));
            return;
        }

        let fixture = create_profile_home().unwrap();
        let test_name = module_path!().split_once("::").unwrap().1;
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("{test_name}::quota_profile_survives_deleted_inherited_tmpdir"),
            ])
            .env(PROBE, "1")
            .env("TMPDIR", fixture.path().join("removed-session"))
            .status()
            .unwrap();
        assert!(status.success());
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

    #[tokio::test]
    async fn successful_cli_usage_fills_missing_subscription_without_replacing_quota() {
        let payload = json!({
            "status": "SUCCESS",
            "command": {"name": "usage", "data": {"description": "Quota", "groups": [
                {"name": "Gemini", "buckets": [{"id": "gemini-5h", "window": "5h", "remaining_fraction": 0.75}]}
            ]}}
        });
        let mut quota = normalize_usage(payload.to_string().as_bytes(), b"", true).unwrap();
        assert_eq!(quota.subscription_tier, None);

        assert!(fill_missing_subscription_tier(&mut quota, async { Err("timeout".into()) }).await.is_err());
        assert_eq!(quota.subscription_tier, None);

        fill_missing_subscription_tier(&mut quota, async { Ok(Some("G1_ULTRA_LITE_TIER".into())) }).await.unwrap();
        assert_eq!(quota.subscription_tier.as_deref(), Some("G1_ULTRA_LITE_TIER"));
        assert_eq!(quota.quota_summary_groups.as_ref().unwrap()[0].windows[0].percentage, 75);

        fill_missing_subscription_tier(&mut quota, async { panic!("known tiers do not make another request") }).await.unwrap();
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
    fn region_rejection_preserves_the_official_stderr_and_exit_code() {
        let official = "Error: Eligibility check failed: Your current account is not eligible for Antigravity, because it is not currently available in your location.";
        let stderr = format!("warning: CLI startup message\n{official}\n");
        let token = TokenData::new("access".into(), "refresh".into(), 3600, None, None, None);
        let kind = normalize_usage(b"", stderr.as_bytes(), false).unwrap_err();
        assert_eq!(kind, QuotaError::RegionIneligible);
        let failure = command_failure(kind, Some(1), b"", stderr.as_bytes(), &token, None);
        assert_eq!(failure.detail.as_deref(), Some(official));
        assert_eq!(failure.exit_code, Some(1));
        assert_eq!(
            normalize_usage(b"", b"Error: Eligibility check failed", false).unwrap_err(),
            QuotaError::Failed
        );
    }

    #[test]
    fn only_classifies_google_userinfo_eof_as_a_connection_failure() {
        let stderr = br#"Error: Eligibility check failed: Get "https://www.googleapis.com/oauth2/v2/userinfo": EOF"#;
        assert_eq!(
            normalize_usage(b"", stderr, false).unwrap_err(),
            QuotaError::UserinfoConnectionClosed
        );
        assert_eq!(
            normalize_usage(b"", b"Error: reading ACP frame: EOF", false).unwrap_err(),
            QuotaError::Failed
        );
    }

    #[test]
    fn diagnostic_does_not_store_account_credentials() {
        let token = TokenData::new(
            "secret-access".into(),
            "secret-refresh".into(),
            3600,
            None,
            None,
            None,
        );
        let failure = command_failure(
            QuotaError::Failed,
            Some(1),
            b"",
            b"Error: token=secret-access, renewed=ya29.new-access-credential\n",
            &token,
            None,
        );
        assert_eq!(
            failure.detail.as_deref(),
            Some("Error: token=[REDACTED], renewed=[REDACTED]")
        );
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

    #[tokio::test]
    async fn version_cache_reuses_compatible_probe_and_invalidates_on_file_change() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("agy-stub");
        fs::write(&binary, b"v1").unwrap();

        let cache = CliVersionCache::default();
        let calls = AtomicUsize::new(0);

        let stamp1 = CliBinaryStamp::for_binary(&binary);
        assert!(stamp1.is_some());

        let first = cache
            .resolve_with(stamp1.clone(), || async {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok("1.5.25".to_string())
            })
            .await
            .unwrap();
        let second = cache
            .resolve_with(stamp1, || async {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok("should-not-run".to_string())
            })
            .await
            .unwrap();
        assert_eq!(first, "1.5.25");
        assert_eq!(second, "1.5.25");
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Replacing the binary with different content/size invalidates the cache.
        fs::write(&binary, b"v2-longer-binary").unwrap();
        let stamp2 = CliBinaryStamp::for_binary(&binary);
        let third = cache
            .resolve_with(stamp2, || async {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok("1.5.26".to_string())
            })
            .await
            .unwrap();
        assert_eq!(third, "1.5.26");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn version_cache_does_not_reuse_versions_from_batch_launchers() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("installed-version.txt");
        let cache = CliVersionCache::default();
        for extension in ["cmd", "BAT"] {
            let shim = dir.path().join(format!("agy.{extension}"));
            fs::write(
                &shim,
                b"@echo off\r\ntype \"%~dp0installed-version.txt\"\r\n",
            )
            .unwrap();

            for version in ["1.5.25", "1.5.26"] {
                // Replacing only the delegated installation leaves the shim untouched.
                fs::write(&target, version).unwrap();
                let detected = cache
                    .resolve_with(CliBinaryStamp::for_binary(&shim), || async {
                        let stdout = tokio::process::Command::new(&shim)
                            .arg("--version")
                            .output()
                            .await
                            .unwrap();
                        assert!(stdout.status.success(), "{stdout:?}");
                        Ok(String::from_utf8(stdout.stdout).unwrap())
                    })
                    .await
                    .unwrap();
                assert_eq!(detected.trim(), version);
            }
        }
    }

    #[tokio::test]
    async fn version_cache_coalesces_concurrent_probes_and_recovers_after_failure() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        use tokio::sync::Notify;

        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("agy-stub");
        fs::write(&binary, b"v1").unwrap();
        let stamp = CliBinaryStamp::for_binary(&binary).unwrap();

        let cache = Arc::new(CliVersionCache::default());
        let calls = Arc::new(AtomicUsize::new(0));
        let entered = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());

        // First probe fails after a second waiter joins; waiter must wake and retry.
        let leader = {
            let cache = Arc::clone(&cache);
            let calls = Arc::clone(&calls);
            let entered = Arc::clone(&entered);
            let release = Arc::clone(&release);
            let stamp = stamp.clone();
            tokio::spawn(async move {
                cache
                    .resolve_with(Some(stamp), || async move {
                        calls.fetch_add(1, Ordering::SeqCst);
                        entered.notify_one();
                        release.notified().await;
                        Err(QuotaError::Timeout.into())
                    })
                    .await
            })
        };
        entered.notified().await;

        let follower = {
            let cache = Arc::clone(&cache);
            let calls = Arc::clone(&calls);
            let stamp = stamp.clone();
            tokio::spawn(async move {
                cache
                    .resolve_with(Some(stamp), || async move {
                        calls.fetch_add(1, Ordering::SeqCst);
                        Ok("1.5.25".to_string())
                    })
                    .await
            })
        };
        tokio::task::yield_now().await;
        release.notify_one();

        assert!(leader.await.unwrap().is_err());
        assert_eq!(follower.await.unwrap().unwrap(), "1.5.25");
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        // Now test successful concurrent coalescing on a fresh stamp.
        fs::write(&binary, b"v2-fresh").unwrap();
        let fresh_stamp = CliBinaryStamp::for_binary(&binary).unwrap();
        let coalesced_calls = Arc::new(AtomicUsize::new(0));
        let started = Arc::new(Notify::new());
        let gate = Arc::new(Notify::new());

        let first = {
            let cache = Arc::clone(&cache);
            let coalesced_calls = Arc::clone(&coalesced_calls);
            let started = Arc::clone(&started);
            let gate = Arc::clone(&gate);
            let stamp = fresh_stamp.clone();
            tokio::spawn(async move {
                cache
                    .resolve_with(Some(stamp), || async move {
                        coalesced_calls.fetch_add(1, Ordering::SeqCst);
                        started.notify_one();
                        gate.notified().await;
                        Ok("1.5.27".to_string())
                    })
                    .await
            })
        };
        started.notified().await;

        let second = {
            let cache = Arc::clone(&cache);
            let coalesced_calls = Arc::clone(&coalesced_calls);
            let stamp = fresh_stamp.clone();
            tokio::spawn(async move {
                cache
                    .resolve_with(Some(stamp), || async move {
                        coalesced_calls.fetch_add(1, Ordering::SeqCst);
                        Ok("should-not-run".to_string())
                    })
                    .await
            })
        };
        tokio::task::yield_now().await;
        gate.notify_one();

        assert_eq!(first.await.unwrap().unwrap(), "1.5.27");
        assert_eq!(second.await.unwrap().unwrap(), "1.5.27");
        assert_eq!(coalesced_calls.load(Ordering::SeqCst), 1);
    }
}
