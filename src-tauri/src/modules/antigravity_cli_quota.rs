use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::sync::{OnceCell, Semaphore};
use uuid::Uuid;

use crate::commands::account::cli_launch::{antigravity_cli_proxy_pairs, find_cli};
use crate::models::account::{AgyCliDiagnostic, AgyProxySource, AgyQuotaError};
use crate::models::{Account, CreditInfo, QuotaData, TokenData};

use super::antigravity_background::{self, Input};
use super::antigravity_cli_install::{binary_fingerprint, BinaryFingerprint, VERSION_PROBE_TIMEOUT};
use super::antigravity_proxy::LaunchProxy;
use super::t3code_provider_bindings::antigravity_identity::{parse_identity, FORCE_PROFILE_TOKEN};

pub(crate) const MINIMUM_VERSION: (u32, u32, u32) = (1, 5, 22);
const OUTPUT_LIMIT: u64 = 256 * 1024;
const INSTALLATION_ID_FILE: &str = "installation_id";
pub(super) const REGION_REJECTION: &str = "your current account is not eligible for antigravity, because it is not currently available in your location";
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
    CliOutdated,
    AuthRequired,
    InvalidGrant,
    VerificationRequired,
    TosViolation,
    SubscriptionRequired,
    RegionIneligible,
    IdentityMismatch,
    Io,
    Timeout,
    UserinfoConnectionClosed,
    QuotaUnsupported,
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
            Self::TosViolation => "TOS_VIOLATION",
            Self::VerificationRequired => "VALIDATION_REQUIRED",
            Self::SubscriptionRequired => "SUBSCRIPTION_REQUIRED",
            Self::RegionIneligible => "ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE",
            Self::IdentityMismatch => "ANTIGRAVITY_QUOTA_CLI_IDENTITY_MISMATCH",
            Self::Io => "ANTIGRAVITY_QUOTA_CLI_IO",
            Self::Timeout => "ANTIGRAVITY_QUOTA_CLI_TIMEOUT",
            Self::UserinfoConnectionClosed => "ANTIGRAVITY_QUOTA_CLI_USERINFO_CONNECTION_CLOSED",
            Self::QuotaUnsupported => "ANTIGRAVITY_QUOTA_UNSUPPORTED",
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
            validation_url: None,
            appeal_url: None,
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

// agy 1.6 also emits a plain-text login prompt even with usage --json.
pub(super) fn is_usage_sign_in_prompt(lowercase: &str) -> bool {
    lowercase.contains("please sign in to view account usage")
        || lowercase.contains("launch the cli without arguments to sign in")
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
            let plain_login_prompt = !success && other.is_err()
                && is_usage_sign_in_prompt(&String::from_utf8_lossy(bytes).to_ascii_lowercase());
            let error = other
                .ok()
                .and_then(|payload| payload.error)
                .unwrap_or_default();
            let stderr = String::from_utf8_lossy(stderr);
            let message = format!("{error}\n{stderr}").to_ascii_lowercase();
            return Err(
                if super::quota::is_tos_denial(&message)
                    || message
                        .contains("your account is blocked due to a terms of service violation")
                {
                    QuotaError::TosViolation
                } else if message.contains("invalid_grant") {
                    QuotaError::InvalidGrant
                } else if message.contains("validation_required")
                    || message.contains("verify your account")
                    || message.contains("verification required.")
                    || message.contains("account verification is required")
                    || message.contains("verify: https://")
                    || message.contains("verify account: https://")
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
                    || is_usage_sign_in_prompt(&message)
                    || plain_login_prompt
                {
                    QuotaError::AuthRequired
                } else if !success
                    && message.lines().any(|line| {
                        line.contains("https://www.googleapis.com/oauth2/v2/userinfo")
                            && line.trim_end().ends_with(": eof")
                    })
                {
                    QuotaError::UserinfoConnectionClosed
                } else if (message.contains("not supported")
                    || message.contains("not available for")
                    || message.contains("unsupported"))
                    && (message.contains("usage")
                        || message.contains("quota")
                        || message.contains("enterprise")
                        || message.contains("workspace")
                        || message.contains("team"))
                {
                    QuotaError::QuotaUnsupported
                } else if success {
                    QuotaError::UnsupportedResponse
                } else {
                    QuotaError::Failed
                },
            );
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
    use super::antigravity_cli_error::CliError;
    let secrets = [
        token.access_token.as_str(),
        token.refresh_token.as_str(),
        token.id_token.as_deref().unwrap_or_default(),
        proxy_url.unwrap_or_default(),
    ];
    let stderr_text = String::from_utf8_lossy(stderr);
    let region = (kind == QuotaError::RegionIneligible)
        .then(|| {
            stderr_text
                .lines()
                .rev()
                .find(|line| line.to_ascii_lowercase().contains(REGION_REJECTION))
        })
        .flatten();
    let failure = region
        .map(|line| CliError::parse(line, &secrets))
        .or_else(|| CliError::from_output(stdout, stderr, &secrets))
        .or_else(|| {
            stderr_text
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .map(|line| CliError::parse(line, &secrets))
        })
        .unwrap_or_default();
    AgyQuotaError {
        reason: kind.code().to_owned(),
        detail: (!failure.message.is_empty()).then_some(failure.message),
        validation_url: failure.validation_url,
        appeal_url: failure.appeal_url,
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
        return Err(QuotaError::QuotaUnsupported);
    }
    let summary = json!({"groups": groups});
    super::quota::quota_data_from_composer_snapshot(Some(&summary), None)
        .map(|snapshot| snapshot.quota)
        .ok_or(QuotaError::UnsupportedResponse)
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
    fs::create_dir_all(&profile).map_err(|_| QuotaError::Io)?;
    // Keep the CLI installation stable without persisting credentials, logs, or CLI caches.
    let installation_id =
        account_installation_id(data_dir, &account.id).map_err(|_| QuotaError::Io)?;
    fs::write(
        profile.join(INSTALLATION_ID_FILE),
        installation_id.to_string(),
    )
    .map_err(|_| QuotaError::Io)?;
    super::antigravity_credential::write_cli_profile_token(&profile, account)
        .map_err(|_| QuotaError::Io)
}

fn read_profile_log(path: &Path) -> io::Result<Vec<u8>> {
    let mut log = Vec::new();
    match File::open(path.join("cli.log")) {
        Ok(file) => {
            file.take(OUTPUT_LIMIT).read_to_end(&mut log)?;
            if !log.trim_ascii().is_empty() {
                return Ok(log);
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    // agy 1.6.4 leaves cli.log empty in the temporary profile. Only the
    // newest timestamped log can attest to the current account.
    let mut newest = None;
    for entry in fs::read_dir(path.join("log"))? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_str().is_some_and(|s| s.starts_with("cli-") && s.ends_with(".log")) {
            newest = newest.max(Some(entry.path()));
        }
    }
    log.clear();
    File::open(newest.ok_or(io::ErrorKind::NotFound)?)?
        .take(OUTPUT_LIMIT)
        .read_to_end(&mut log)?;
    Ok(log)
}

fn verify_profile(path: &Path, email: &str) -> Result<(), QuotaError> {
    let log = read_profile_log(path).map_err(|_| QuotaError::IdentityMismatch)?;
    let identity =
        parse_identity(&String::from_utf8_lossy(&log)).ok_or(QuotaError::IdentityMismatch)?;
    if identity.uses_file_storage && identity.email.eq_ignore_ascii_case(email.trim()) {
        Ok(())
    } else {
        Err(QuotaError::IdentityMismatch)
    }
}

fn read_renewed_token(path: &Path, stored: &TokenData) -> Option<TokenData> {
    let filename = if stored.is_unified_oauth() {
        super::antigravity_credential::CLI_UNIFIED_TOKEN_FILE
    } else {
        super::antigravity_credential::CLI_TOKEN_FILE
    };
    let file = File::open(path.join(filename)).ok()?;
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
    let mut command = antigravity_background::command(binary).map_err(|_| QuotaError::Io)?;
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
        .env_remove("CLOUD_CODE_URL");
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

pub(super) async fn run(
    command: Command,
    timeout: Duration,
) -> Result<(ExitStatus, Vec<u8>, Vec<u8>), QuotaError> {
    tokio::time::timeout(timeout, async {
        let child = antigravity_background::spawn(command, Input::Null).await?;
        #[cfg(not(unix))]
        let mut child = child;
        #[cfg(unix)]
        let mut owner = super::antigravity_background::ProbeChild::new(child);
        #[cfg(unix)]
        let child = owner.child();
        let stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let stderr = child.stderr.take().ok_or(io::ErrorKind::BrokenPipe)?;
        tokio::try_join!(child.wait(), read_output(stdout), read_output(stderr))
    })
    .await
    .map_err(|_| QuotaError::Timeout)?
    .map_err(|_| QuotaError::Io)
}

pub(super) async fn profile_command(
    account: Account,
) -> Result<(tempfile::TempDir, Command), String> {
    let binary = super::antigravity_unified_oauth::resolve_unified_cli().await?;
    let proxy = super::antigravity_proxy::launch_proxy(&account.id).await?;
    let mode = super::antigravity_unified_oauth::LoginMode::for_token(&account.token);
    let home = tokio::task::spawn_blocking(move || {
        let home = create_profile_home().map_err(|_| QuotaError::Io.code())?;
        let data = super::account::get_data_dir()?;
        write_account_profile(home.path(), &data, &account).map_err(|e| e.code())?;
        Ok::<_, String>(home)
    })
    .await
    .map_err(|e| e.to_string())??;
    let mut cmd = command(&binary, home.path()).map_err(|e| e.code())?;
    mode.configure(&mut cmd);
    cmd.envs(antigravity_cli_proxy_pairs(&proxy).into_iter().flatten());
    Ok((home, cmd))
}

pub(super) async fn list_models(account: Account) -> Result<Vec<u8>, String> {
    let _slot = CLI_SLOTS
        .acquire()
        .await
        .map_err(|_| QuotaError::Io.code())?;
    let (_home, mut cmd) = profile_command(account).await?;
    cmd.arg("models");
    let (status, stdout, _) = run(cmd, Duration::from_secs(25))
        .await
        .map_err(|e| e.code())?;
    if !status.success() {
        return Err("WAKEUP_ACP_PROCESS_FAILED".into());
    }
    Ok(stdout)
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

type CliVersion = (String, (u32, u32, u32));

// Share only the version of the current executable. No lock spans a process
// launch, and a failed or cancelled probe leaves the cell uninitialized.
fn version_probe(binary: &Path) -> Arc<OnceCell<CliVersion>> {
    // The wrapper can remain unchanged when its target CLI is upgraded.
    #[cfg(windows)]
    if binary.extension().and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd"))
    {
        return Arc::default();
    }
    static LAST: Mutex<Option<(BinaryFingerprint, Arc<OnceCell<CliVersion>>)>> = Mutex::new(None);
    let Some(file) = binary_fingerprint(binary).filter(|file| file.modified.is_some()) else {
        return Arc::default();
    };
    let mut last = LAST.lock().unwrap_or_else(|error| error.into_inner());
    if let Some((cached, probe)) = last.as_ref() {
        if *cached == file {
            return probe.clone();
        }
    }
    let probe = Arc::new(OnceCell::new());
    *last = Some((file, probe.clone()));
    probe
}

// Check the version before writing credentials. The quota and unified-login
// paths share the same executable probe but enforce different minimum versions.
async fn read_cli_version(
    binary: &Path,
    home: &Path,
    timeout: Duration,
    diagnostic: Option<(&TokenData, &mut Option<String>)>,
) -> Result<CliVersion, AgyQuotaError> {
    let mut probe = command(binary, home)?;
    probe.arg("--version");
    let (status, stdout, stderr) = run(probe, timeout).await?;
    let parsed = parse_cli_version(&stdout).or_else(|| parse_cli_version(&stderr));
    if !status.success() {
        if let Some((token, cli_version)) = diagnostic {
            *cli_version = parsed.map(|(text, _)| text);
            return Err(command_failure(
                QuotaError::Io,
                status.code(),
                &stdout,
                &stderr,
                token,
                None,
            ));
        }
        return Err(QuotaError::Failed.into());
    }
    parsed.ok_or_else(|| QuotaError::UnsupportedResponse.into())
}

pub(super) async fn installed_cli_version(binary: &Path) -> Result<CliVersion, String> {
    let executable = binary.to_owned();
    let cell = tokio::task::spawn_blocking(move || version_probe(&executable))
        .await
        .map_err(|_| "ANTIGRAVITY_CLI_PROBE_IO")?;
    cell.get_or_try_init(|| async {
        let home = tokio::task::spawn_blocking(create_profile_home)
            .await
            .map_err(|_| QuotaError::Io)?
            .map_err(|_| QuotaError::Io)?;
        read_cli_version(binary, home.path(), VERSION_PROBE_TIMEOUT, None).await
    })
    .await
    .cloned()
    .map_err(|error| {
        match error.reason.as_str() {
            "ANTIGRAVITY_QUOTA_CLI_TIMEOUT" => "ANTIGRAVITY_CLI_PROBE_TIMEOUT",
            "ANTIGRAVITY_QUOTA_CLI_INVALID_RESPONSE" => "ANTIGRAVITY_CLI_PROBE_INVALID_VERSION",
            "ANTIGRAVITY_QUOTA_CLI_FAILED" => "ANTIGRAVITY_CLI_PROBE_FAILED",
            _ => "ANTIGRAVITY_CLI_PROBE_IO",
        }
        .to_owned()
    })
}

async fn fetch_with_cli(
    account: &Account,
    binary: &Path,
    proxy: Option<Vec<(String, String)>>,
    cli_version: &mut Option<String>,
) -> Result<QuotaSnapshot, AgyQuotaError> {
    let executable = binary.to_owned();
    let (home, version) = tokio::task::spawn_blocking(move || {
        create_profile_home().map(|home| (home, version_probe(&executable)))
    })
    .await
    .map_err(|_| QuotaError::Io)?
    .map_err(|error| AgyQuotaError {
        detail: Some(error.to_string()),
        ..QuotaError::Io.into()
    })?;
    let (text, current) = version
        .get_or_try_init(|| {
            read_cli_version(
                binary, home.path(), VERSION_PROBE_TIMEOUT, Some((&account.token, cli_version)),
            )
        })
        .await?;
    *cli_version = Some(text.clone());
    if *current < MINIMUM_VERSION
        || (account.token.is_unified_oauth()
            && *current < super::antigravity_unified_oauth::UNIFIED_LOGIN_MIN_VERSION)
    {
        return Err(QuotaError::CliOutdated.into());
    }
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
    let mode = super::antigravity_unified_oauth::LoginMode::for_token(&account.token);
    let mut usage = command(binary, home.path())?;
    mode.configure(&mut usage);
    usage
        .args(["usage", "--json"])
        .envs(proxy.iter().flatten().cloned());
    let (status, stdout, stderr) = run(usage, Duration::from_secs(30)).await?;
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
        mode.configure(&mut credits);
        credits.args(CREDITS_ARGS).envs(proxy.into_iter().flatten());
        let (status, stdout, stderr) = run(credits, Duration::from_secs(12)).await?;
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
    #[test]
    fn explicit_service_denial_is_not_a_generic_cli_error() {
        let text = b"This service has been disabled in this account for violation of Terms of Service.";
        assert!(matches!(command_data::<CreditsData>(b"", text, false, "credits"), Err(QuotaError::TosViolation)));
        assert!(!matches!(command_data::<CreditsData>(b"", b"Permission denied", false, "credits"), Err(QuotaError::TosViolation)));
    }

    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn quota_probes_share_only_successful_versions_of_the_same_binary() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("agy");
        fs::write(
            &binary,
            r#"#!/bin/sh
test "$1" = --version || exit 2
echo probe >> "$0.calls"
if [ ! -f "$0.ready" ]; then exit 1; fi
echo 1.5.29
"#,
        )
        .unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
        let probe = |path: PathBuf| async move {
            // Stop at the existing auth check. No quota or account storage is accessed.
            let account = Account::new(
                "version-only".into(),
                "probe@example.invalid".into(),
                TokenData::new(String::new(), String::new(), 0, None, None, None),
            );
            let mut version = None;
            let err = fetch_with_cli(&account, &path, None, &mut version)
                .await
                .err()
                .unwrap();
            (err.reason, version)
        };
        assert_eq!(probe(binary.clone()).await.0, QuotaError::Io.code());
        fs::write(binary.with_extension("ready"), "").unwrap();
        let expected = (
            QuotaError::AuthRequired.code().to_owned(),
            Some("1.5.29".to_owned()),
        );
        let (a, b) = tokio::join!(probe(binary.clone()), probe(binary.clone()));
        assert_eq!(a, expected);
        assert_eq!(b, expected);
        assert_eq!(probe(binary.clone()).await, expected);
        assert_eq!(installed_cli_version(&binary).await.unwrap().1, (1, 5, 29));
        assert_eq!(
            fs::read_to_string(binary.with_extension("calls"))
                .unwrap()
                .lines()
                .count(),
            2
        );

        fs::write(&binary, "#!/bin/sh\necho 1.5.30\n").unwrap();
        assert_eq!(probe(binary.clone()).await.1.as_deref(), Some("1.5.30"));
        fs::write(&binary, "#!/bin/sh\necho 1.5.21\n").unwrap();
        File::options()
            .write(true)
            .open(&binary)
            .unwrap()
            .set_modified(std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(60))
            .unwrap();
        assert_eq!(probe(binary.clone()).await.0, QuotaError::CliOutdated.code());
        fs::write(&binary, "#!/bin/sh\necho unrecognized\n").unwrap();
        assert_eq!(
            installed_cli_version(&binary).await.unwrap_err(),
            "ANTIGRAVITY_CLI_PROBE_INVALID_VERSION"
        );
        assert_eq!(probe(binary.clone()).await.0, QuotaError::UnsupportedResponse.code());
        fs::write(&binary, "#!/bin/sh\nexit 1\n").unwrap();
        assert_eq!(
            installed_cli_version(&binary).await.unwrap_err(),
            "ANTIGRAVITY_CLI_PROBE_FAILED"
        );
        // Slow Windows cold starts observed in #3865 exceeded the old four-second limit.
        fs::write(&binary, "#!/bin/sh\nsleep 4.2\necho 1.6.1 >&2\n").unwrap();
        let (oauth, quota) = tokio::join!(installed_cli_version(&binary), probe(binary.clone()));
        assert_eq!(oauth.unwrap().1, (1, 6, 1));
        assert_eq!(quota.1.as_deref(), Some("1.6.1"));
    }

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

    #[test]
    fn requires_the_usage_command_and_a_compatible_cli() {
        assert_eq!(parse_cli_version(b"1.5.22\n").unwrap().1, MINIMUM_VERSION);
        assert!(parse_cli_version(b"2.0.0").unwrap().1 > MINIMUM_VERSION);
        assert!(parse_cli_version(b"1.5.21").unwrap().1 < MINIMUM_VERSION);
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
    fn usage_login_prompt_requires_reauthorization_on_either_cli_stream() {
        const SIGN_IN: &[u8] = b"Error: Please sign in to view account usage. Launch the CLI without arguments to sign in.\n";
        for (stdout, stderr) in [
            (SIGN_IN, &b""[..]),
            (&b""[..], SIGN_IN),
            (&b""[..], &b"Launch the CLI without arguments to sign in."[..]),
            (&br#"{"status":"ERROR","error":"Please sign in to view account usage."}"#[..], &b""[..]),
        ] {
            assert_eq!(normalize_usage(stdout, stderr, false).unwrap_err(), QuotaError::AuthRequired);
        }
        assert_ne!(
            normalize_usage(b"", b"Error: connection timed out", false).unwrap_err(),
            QuotaError::AuthRequired
        );
    }

    #[test]
    fn verification_link_is_separate_from_the_quota_diagnostic() {
        let stderr = b"Error: Verification required.\nVerify account: https://accounts.google.com/check?id=5";
        let kind = normalize_usage(b"", stderr, false).unwrap_err();
        assert_eq!(kind, QuotaError::VerificationRequired);
        let token = TokenData::new("access".into(), "refresh".into(), 3600, None, None, None);
        let failure = command_failure(kind, Some(1), b"", stderr, &token, None);
        assert_eq!(
            failure.detail.as_deref(),
            Some("Error: Verification required.")
        );
        assert_eq!(
            failure.validation_url.as_deref(),
            Some("https://accounts.google.com/check?id=5")
        );
        assert!(failure.appeal_url.is_none());
    }

    #[test]
    fn saved_legacy_login_can_surface_a_pending_plan_verification() {
        let output = br#"{"status":"ERROR","error":"Account verification is required for your personal Antigravity plan. (https://accounts.google.com/check?id=7)"}"#;
        let kind = normalize_usage(output, b"", false).unwrap_err();
        let token = TokenData::new("access".into(), "refresh".into(), 3600, None, None, None);
        let error = command_failure(kind, Some(1), output, b"", &token, None);
        assert_eq!(error.reason, "VALIDATION_REQUIRED");
        assert_eq!(
            error.validation_url.as_deref(),
            Some("https://accounts.google.com/check?id=7")
        );
        assert!(!error.detail.unwrap().contains("[REDACTED]"));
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
    fn falls_back_to_newest_rotated_cli_log_when_cli_log_is_empty_or_missing() {
        let profile = tempfile::tempdir().unwrap();
        let log_dir = profile.path().join("log");
        fs::create_dir_all(&log_dir).unwrap();
        // Empty cli.log matches agy 1.6.4 behavior.
        fs::write(profile.path().join("cli.log"), "").unwrap();

        let old_log = "composite_token_storage.go:267] Using file-based token storage\nserver_oauth.go:390] applyAuthResult: email=other@example.invalid, authMethod=consumer\n";
        let new_log = "composite_token_storage.go:267] Using file-based token storage\nserver_oauth.go:390] applyAuthResult: email=quota@example.invalid, authMethod=consumer\n";
        fs::write(log_dir.join("cli-20261225_190000.log"), old_log).unwrap();
        fs::write(log_dir.join("cli-20261225_195050.log"), new_log).unwrap();
        assert!(verify_profile(profile.path(), "QUOTA@example.invalid").is_ok());
        assert_eq!(
            verify_profile(profile.path(), "other@example.invalid"),
            Err(QuotaError::IdentityMismatch)
        );

        // Missing cli.log also reads the newest rotated log.
        fs::remove_file(profile.path().join("cli.log")).unwrap();
        assert!(verify_profile(profile.path(), "quota@example.invalid").is_ok());

        // Non-empty cli.log must not fall back to rotated logs.
        fs::write(
            profile.path().join("cli.log"),
            "server_oauth.go:390] applyAuthResult: email=other@example.invalid\n",
        )
        .unwrap();
        assert_eq!(
            verify_profile(profile.path(), "quota@example.invalid"),
            Err(QuotaError::IdentityMismatch)
        );

        // Rotated log missing file-storage marker fails closed.
        fs::remove_file(profile.path().join("cli.log")).unwrap();
        fs::write(
            log_dir.join("cli-20261225_195959.log"),
            "server_oauth.go:390] applyAuthResult: email=quota@example.invalid\n",
        )
        .unwrap();
        assert_eq!(
            verify_profile(profile.path(), "quota@example.invalid"),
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

    #[test]
    fn empty_usage_groups_or_unsupported_enterprise_message_map_to_quota_unsupported() {
        let empty = br#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[]}}}"#;
        assert_eq!(
            normalize_usage(empty, b"", true).unwrap_err(),
            QuotaError::QuotaUnsupported
        );
        let stderr = b"Error: usage quota is not supported for enterprise workspace accounts";
        assert_eq!(
            normalize_usage(b"", stderr, false).unwrap_err(),
            QuotaError::QuotaUnsupported
        );
    }
}
