//! Non-blocking, single-flight detection and installation for official Antigravity CLI (`agy`).
//!
//! Guarantees:
//! 1. No duplicate installation: pre-checks and re-verifies unified login compatibility
//!    under the exclusive install lock before downloading anything.
//! 2. No concurrent multi-install: in-process single-flight `JOB` state joins concurrent callers,
//!    and a non-blocking cross-process `fs2` lock prevents multi-process races.
//! 3. No UI/runtime hangs: probes cache binary file fingerprints, run in isolated headless mode
//!    with bounded timeouts and `kill_on_drop`, downloads enforce per-chunk idle timeouts and
//!    total deadlines, and staging/publishing are cancellable and atomic.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

use fs2::FileExt;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::commands::account::cli_launch::{detect_cli, find_cli};
use crate::commands::cli_launch_path::executable_file;
use crate::modules::antigravity_cli_quota::{parse_cli_version, MINIMUM_VERSION};
use crate::modules::{account, config, logger};
use super::antigravity_unified_oauth::UNIFIED_LOGIN_MIN_VERSION;

const MANIFEST_BASE_URL: &str =
    "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests";
const ALLOWED_HOSTS: [&str; 2] = [
    "antigravity-cli-auto-updater-974169037036.us-central1.run.app",
    "storage.googleapis.com",
];
pub(super) const VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(12);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const MANIFEST_TIMEOUT: Duration = Duration::from_secs(15);
const CHUNK_IDLE_TIMEOUT: Duration = Duration::from_secs(20);
const INSTALL_DEADLINE: Duration = Duration::from_secs(180);
const MISSING_CACHE_TTL: Duration = Duration::from_secs(2);
const MAX_MANIFEST_BYTES: usize = 64 * 1024;
const MAX_EXTRACTED_BYTES: u64 = 1024 * 1024 * 1024;
const PROGRESS_REPORT_STEP_BYTES: u64 = 64 * 1024;
const PUBLISH_RENAME_ATTEMPTS: u32 = 10;
const PUBLISH_RENAME_INITIAL_DELAY: Duration = Duration::from_millis(50);
const PUBLISH_RENAME_MAX_DELAY: Duration = Duration::from_millis(400);

pub const OFFICIAL_GUIDE_URL: &str = "https://antigravity.google/download#antigravity-cli";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AntigravityCliInstallStatus {
    pub supported: bool,
    // Existing consumers (quota, independent CLI and ACP) use the lower minimum.
    pub minimum_version: String,
    pub unified_minimum_version: String,
    pub unified_ready: bool,
    pub ready: bool,
    pub state: String,
    pub resolved_path: Option<String>,
    pub configured_path: Option<String>,
    pub uses_configured_path: bool,
    pub default_install_path: Option<String>,
    pub install_command: String,
    pub guide_url: String,
    pub installed_version: Option<String>,
    pub target_version: Option<String>,
    pub job_id: Option<String>,
    pub phase: String,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct ReleaseManifest {
    version: String,
    url: String,
    sha512: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BinaryFingerprint {
    path: PathBuf,
    len: u64,
    pub(super) modified: Option<SystemTime>,
}

#[derive(Clone, Debug)]
struct CachedProbe {
    checked_at: Instant,
    configured_path: String,
    fingerprint: Option<BinaryFingerprint>,
    state: String,
    ready: bool,
    installed_version: Option<String>,
}

#[derive(Clone)]
struct InstallJob {
    status: AntigravityCliInstallStatus,
    control: InstallControl,
}

#[derive(Clone)]
pub(crate) struct InstallControl {
    cancelled: Arc<AtomicU8>,
    deadline: Instant,
    job_id: Option<String>,
}

static JOB: LazyLock<Mutex<Option<InstallJob>>> = LazyLock::new(|| Mutex::new(None));
static PROBE_FLIGHT: LazyLock<tokio::sync::Mutex<()>> =
    LazyLock::new(|| tokio::sync::Mutex::new(()));
static PROBE_CACHE: LazyLock<Mutex<Option<CachedProbe>>> = LazyLock::new(|| Mutex::new(None));

impl InstallControl {
    fn new(job_id: String) -> Self {
        Self {
            cancelled: Arc::new(AtomicU8::new(0)),
            deadline: Instant::now() + INSTALL_DEADLINE,
            job_id: Some(job_id),
        }
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        if self.cancelled.load(Ordering::Acquire) == 1 {
            return Err("ANTIGRAVITY_CLI_INSTALL_CANCELLED".into());
        }
        if Instant::now() >= self.deadline {
            return Err("ANTIGRAVITY_CLI_INSTALL_TIMEOUT".into());
        }
        Ok(())
    }

    fn cancel(&self) {
        self.cancelled.store(1, Ordering::Release);
    }

    fn update(&self, mutate: impl FnOnce(&mut AntigravityCliInstallStatus)) {
        if let Ok(mut guard) = JOB.lock() {
            if let Some(job) = guard
                .as_mut()
                .filter(|job| job.status.job_id == self.job_id)
            {
                mutate(&mut job.status);
            }
        }
    }

    fn set_phase(&self, phase: &str) {
        self.update(|status| {
            if is_busy_phase(&status.phase) {
                status.phase = phase.to_owned();
            }
        });
    }

    async fn interrupted(&self) -> String {
        loop {
            if let Err(reason) = self.check() {
                return reason;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    #[cfg(test)]
    fn for_test_cancelled() -> Self {
        let control = Self {
            cancelled: Arc::new(AtomicU8::new(1)),
            deadline: Instant::now() + INSTALL_DEADLINE,
            job_id: None,
        };
        control
    }

    #[cfg(test)]
    fn for_test_timed_out() -> Self {
        Self {
            cancelled: Arc::new(AtomicU8::new(0)),
            deadline: Instant::now(),
            job_id: None,
        }
    }
}

pub(crate) fn is_busy_phase(phase: &str) -> bool {
    matches!(
        phase,
        "checking" | "downloading" | "verifying" | "installing"
    )
}

fn unified_minimum_version() -> String {
    let (major, minor, patch) = UNIFIED_LOGIN_MIN_VERSION;
    format!("{major}.{minor}.{patch}")
}

pub(super) fn supports_unified(version: Option<&str>) -> bool {
    version.and_then(|v| parse_cli_version(v.as_bytes()))
        .is_some_and(|(_, parsed)| parsed >= UNIFIED_LOGIN_MIN_VERSION)
}

fn minimum_version_string() -> String {
    format!(
        "{}.{}.{}",
        MINIMUM_VERSION.0, MINIMUM_VERSION.1, MINIMUM_VERSION.2
    )
}

pub(crate) fn default_install_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(dirs::data_local_dir)
            .map(|dir| dir.join("agy").join("bin").join("agy.exe"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        dirs::home_dir().map(|dir| dir.join(".local").join("bin").join("agy"))
    }
}

pub(crate) fn official_install_command() -> &'static str {
    if cfg!(target_os = "windows") {
        "irm https://antigravity.google/cli/install.ps1 | iex"
    } else {
        "curl -fsSL https://antigravity.google/cli/install.sh | bash"
    }
}

fn is_musl_linux() -> bool {
    #[cfg(target_os = "linux")]
    {
        Path::new("/lib/libc.musl-x86_64.so.1").exists()
            || Path::new("/lib/libc.musl-aarch64.so.1").exists()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

pub(crate) fn platform_manifest_slug() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("darwin_arm64"),
        ("macos", "x86_64") => Some("darwin_amd64"),
        ("windows", "x86_64") => Some("windows_amd64"),
        ("windows", "aarch64") => Some("windows_arm64"),
        ("linux", "aarch64") => Some(if is_musl_linux() {
            "linux_arm64_musl"
        } else {
            "linux_arm64"
        }),
        ("linux", "x86_64") => Some(if is_musl_linux() {
            "linux_amd64_musl"
        } else {
            "linux_amd64"
        }),
        _ => None,
    }
}

pub(super) fn binary_fingerprint(path: &Path) -> Option<BinaryFingerprint> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    Some(BinaryFingerprint {
        path: path.to_path_buf(),
        len: metadata.len(),
        modified: metadata.modified().ok(),
    })
}

pub fn invalidate_probe_cache() {
    if let Ok(mut guard) = PROBE_CACHE.lock() {
        *guard = None;
    }
}

async fn probe_binary_version(binary: &Path) -> Result<(String, (u32, u32, u32)), String> {
    let binary = binary.to_path_buf();
    let home = tokio::task::spawn_blocking(|| {
        tempfile::Builder::new()
            .prefix("cockpit-agy-probe-")
            .tempdir()
    })
    .await
    .map_err(|_| "ANTIGRAVITY_CLI_PROBE_IO".to_owned())?
    .map_err(|_| "ANTIGRAVITY_CLI_PROBE_IO".to_owned())?;

    let mut command = Command::new(&binary);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    command
        .arg("--version")
        .current_dir(home.path())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("TMPDIR", home.path())
        .env("TMP", home.path())
        .env("TEMP", home.path())
        .env("AGY_CLI_NONINTERACTIVE_HEADLESS", "1")
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let child = command
        .spawn()
        .map_err(|_| "ANTIGRAVITY_CLI_PROBE_IO".to_owned())?;
    #[cfg(not(unix))]
    let mut child = child;
    #[cfg(unix)]
    let mut owner = super::antigravity_background::ProbeChild::new(child);
    #[cfg(unix)]
    let child = owner.child();
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "ANTIGRAVITY_CLI_PROBE_IO".to_owned())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "ANTIGRAVITY_CLI_PROBE_IO".to_owned())?;

    async fn read_pipe_capped(
        pipe: impl tokio::io::AsyncRead + Unpin,
    ) -> Result<Vec<u8>, std::io::Error> {
        let mut buf = Vec::new();
        pipe.take(16 * 1024).read_to_end(&mut buf).await?;
        Ok(buf)
    }

    let (status, out_bytes, err_bytes) = tokio::time::timeout(VERSION_PROBE_TIMEOUT, async {
        tokio::try_join!(
            child.wait(),
            read_pipe_capped(stdout),
            read_pipe_capped(stderr)
        )
    })
    .await
    .map_err(|_| "ANTIGRAVITY_CLI_PROBE_TIMEOUT".to_owned())?
    .map_err(|_| "ANTIGRAVITY_CLI_PROBE_IO".to_owned())?;

    if !status.success() {
        return Err("ANTIGRAVITY_CLI_PROBE_FAILED".to_owned());
    }
    parse_cli_version(&out_bytes)
        .or_else(|| parse_cli_version(&err_bytes))
        .ok_or_else(|| "ANTIGRAVITY_CLI_PROBE_INVALID_VERSION".to_owned())
}

struct LocalCliSnapshot {
    configured_path: Option<String>,
    uses_configured_path: bool,
    resolved_path: Option<PathBuf>,
    ready: bool,
    state: String,
    installed_version: Option<String>,
}

async fn inspect_local_cli(force: bool) -> LocalCliSnapshot {
    let _flight = PROBE_FLIGHT.lock().await;
    let (configured_raw, resolved, fingerprint) = tokio::task::spawn_blocking(|| {
        let configured = config::get_user_config().antigravity_cli_path;
        let trimmed = configured.trim().to_owned();
        let resolved = if trimmed.is_empty() {
            detect_cli()
        } else {
            let candidate = PathBuf::from(&trimmed);
            executable_file(&candidate).then_some(candidate)
        };
        let fingerprint = resolved.as_deref().and_then(binary_fingerprint);
        (trimmed, resolved, fingerprint)
    })
    .await
    .unwrap_or_else(|_| (String::new(), None, None));

    if !force {
        if let Ok(guard) = PROBE_CACHE.lock() {
            if let Some(cached) = guard.as_ref() {
                let fresh_missing =
                    fingerprint.is_none() && cached.checked_at.elapsed() < MISSING_CACHE_TTL;
                let same_binary = cached.installed_version.is_some()
                    && fingerprint.is_some()
                    && cached.fingerprint == fingerprint;
                if cached.configured_path == configured_raw && (same_binary || fresh_missing) {
                    return LocalCliSnapshot {
                        configured_path: (!configured_raw.is_empty())
                            .then(|| configured_raw.clone()),
                        uses_configured_path: !configured_raw.is_empty() && resolved.is_some(),
                        resolved_path: resolved,
                        ready: cached.ready,
                        state: cached.state.clone(),
                        installed_version: cached.installed_version.clone(),
                    };
                }
            }
        }
    }

    let (ready, state, installed_version) = match resolved.as_deref() {
        None => (false, "missing".to_owned(), None),
        Some(path) => match if force {
            probe_binary_version(path).await
        } else {
            super::antigravity_cli_quota::installed_cli_version(path).await
        } {
            Ok((version_text, parsed)) => {
                if parsed >= MINIMUM_VERSION {
                    (true, "ready".to_owned(), Some(version_text))
                } else {
                    (false, "outdated".to_owned(), Some(version_text))
                }
            }
            Err(_) => (false, "probe_failed".to_owned(), None),
        },
    };

    if let Ok(mut guard) = PROBE_CACHE.lock() {
        *guard = Some(CachedProbe {
            checked_at: Instant::now(),
            configured_path: configured_raw.clone(),
            fingerprint,
            state: state.clone(),
            ready,
            installed_version: installed_version.clone(),
        });
    }

    LocalCliSnapshot {
        configured_path: (!configured_raw.is_empty()).then_some(configured_raw),
        uses_configured_path: resolved.is_some()
            && !config::get_user_config()
                .antigravity_cli_path
                .trim()
                .is_empty(),
        resolved_path: resolved,
        ready,
        state,
        installed_version,
    }
}

fn build_base_status(local: LocalCliSnapshot) -> AntigravityCliInstallStatus {
    let unified_ready = supports_unified(local.installed_version.as_deref());
    AntigravityCliInstallStatus {
        supported: platform_manifest_slug().is_some() && default_install_path().is_some(),
        minimum_version: minimum_version_string(),
        unified_minimum_version: unified_minimum_version(),
        unified_ready,
        ready: local.ready,
        state: local.state,
        resolved_path: local
            .resolved_path
            .map(|path| path.to_string_lossy().into_owned()),
        configured_path: local.configured_path,
        uses_configured_path: local.uses_configured_path,
        default_install_path: default_install_path()
            .map(|path| path.to_string_lossy().into_owned()),
        install_command: official_install_command().to_owned(),
        guide_url: OFFICIAL_GUIDE_URL.to_owned(),
        installed_version: local.installed_version,
        target_version: None,
        job_id: None,
        phase: if unified_ready {
            "installed".to_owned()
        } else {
            "idle".to_owned()
        },
        received_bytes: 0,
        total_bytes: None,
        error: None,
    }
}

pub async fn status(force: bool) -> AntigravityCliInstallStatus {
    if let Ok(guard) = JOB.lock() {
        if let Some(job) = guard.as_ref() {
            if is_busy_phase(&job.status.phase) {
                return job.status.clone();
            }
        }
    }

    let local = inspect_local_cli(force).await;
    let mut base = build_base_status(local);

    if let Ok(guard) = JOB.lock() {
        if let Some(job) = guard.as_ref() {
            if is_busy_phase(&job.status.phase) {
                return job.status.clone();
            }
            if job.status.phase == "installed" && base.unified_ready {
                base.job_id = job.status.job_id.clone();
            }
            if !base.unified_ready && matches!(job.status.phase.as_str(), "failed" | "cancelled") {
                base.phase = job.status.phase.clone();
                base.error = job.status.error.clone();
                base.job_id = job.status.job_id.clone();
                base.target_version = job.status.target_version.clone();
            }
        }
    }
    base
}

pub async fn cancel() -> AntigravityCliInstallStatus {
    let active = JOB
        .lock()
        .ok()
        .and_then(|guard| {
            guard
                .as_ref()
                .filter(|job| is_busy_phase(&job.status.phase))
                .cloned()
        });
    if let Some(job) = active {
        job.control.cancel();
    }
    status(false).await
}

pub async fn start_install() -> Result<AntigravityCliInstallStatus, String> {
    let Some(slug) = platform_manifest_slug() else {
        return Err("ANTIGRAVITY_CLI_UNSUPPORTED_PLATFORM".into());
    };
    let Some(target_path) = default_install_path() else {
        return Err("ANTIGRAVITY_CLI_INSTALL_DIR_UNAVAILABLE".into());
    };

    // An upgrade must not tell quota and isolated CLI consumers that the
    // existing executable disappeared while its replacement downloads.
    let mut initial = status(false).await;
    if is_busy_phase(&initial.phase) || initial.unified_ready {
        return Ok(initial);
    }

    // Single-flight join: concurrent clicks or callers join the running job instead of
    // starting duplicate downloads or competing writes.
    {
        let mut guard = JOB
            .lock()
            .map_err(|_| "ANTIGRAVITY_CLI_STATE_POISONED".to_owned())?;
        if let Some(existing) = guard.as_ref() {
            if is_busy_phase(&existing.status.phase) {
                return Ok(existing.status.clone());
            }
        }

        let job_id = uuid::Uuid::new_v4().to_string();
        let control = InstallControl::new(job_id.clone());
        initial.job_id = Some(job_id);
        initial.phase = "checking".into();
        initial.target_version = None;
        initial.error = None;
        *guard = Some(InstallJob {
            status: initial.clone(),
            control: control.clone(),
        });

        tokio::spawn(async move {
            run_install_job(slug, target_path, control).await;
        });

        Ok(initial)
    }
}

fn acquire_cross_process_lock() -> Result<File, String> {
    let data_dir = account::get_data_dir()?;
    fs::create_dir_all(&data_dir).map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?;
    let lock_path = data_dir.join("antigravity-cli-install.lock");
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?;
    file.try_lock_exclusive()
        .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_BUSY".to_owned())?;
    Ok(file)
}

fn validate_official_https_url(raw: &str) -> Result<reqwest::Url, String> {
    let parsed =
        reqwest::Url::parse(raw.trim()).map_err(|_| "ANTIGRAVITY_CLI_MANIFEST_INVALID".to_owned())?;
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("ANTIGRAVITY_CLI_MANIFEST_INVALID".into());
    }
    let Some(host) = parsed.host_str() else {
        return Err("ANTIGRAVITY_CLI_MANIFEST_INVALID".into());
    };
    if !ALLOWED_HOSTS
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
    {
        return Err("ANTIGRAVITY_CLI_UNTRUSTED_DOWNLOAD_HOST".into());
    }
    Ok(parsed)
}

pub(crate) fn validate_manifest(manifest: &ReleaseManifest) -> Result<(String, reqwest::Url, String), String> {
    let (normalized_version, version_tuple) =
        parse_cli_version(manifest.version.as_bytes()).ok_or("ANTIGRAVITY_CLI_MANIFEST_INVALID")?;
    if version_tuple < UNIFIED_LOGIN_MIN_VERSION {
        return Err("ANTIGRAVITY_CLI_MANIFEST_OUTDATED".into());
    }
    let sha512 = manifest.sha512.trim().to_ascii_lowercase();
    if sha512.len() != 128 || !sha512.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("ANTIGRAVITY_CLI_MANIFEST_INVALID".into());
    }
    let url = validate_official_https_url(&manifest.url)?;
    Ok((normalized_version, url, sha512))
}

fn build_http_client() -> Result<reqwest::Client, String> {
    crate::utils::http::platform_client_builder("antigravity")?
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let host_ok = attempt.url().scheme() == "https"
                && attempt
                    .url()
                    .host_str()
                    .is_some_and(|host| ALLOWED_HOSTS.iter().any(|a| host.eq_ignore_ascii_case(a)));
            if !host_ok {
                attempt.error("untrusted redirect host")
            } else if attempt.previous().len() >= 5 {
                attempt.error("too many redirects")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|_| "ANTIGRAVITY_CLI_HTTP_INIT_FAILED".to_owned())
}

async fn fetch_release_manifest(
    client: &reqwest::Client,
    slug: &str,
    control: &InstallControl,
) -> Result<(String, reqwest::Url, String), String> {
    control.check()?;
    let url = validate_official_https_url(&format!("{MANIFEST_BASE_URL}/{slug}.json"))?;
    let request = async {
        let response = tokio::time::timeout(MANIFEST_TIMEOUT, client.get(url).send())
            .await
            .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_TIMEOUT".to_owned())?
            .map_err(|_| "ANTIGRAVITY_CLI_MANIFEST_DOWNLOAD_FAILED".to_owned())?;
        if !response.status().is_success() {
            return Err("ANTIGRAVITY_CLI_MANIFEST_DOWNLOAD_FAILED".to_owned());
        }
        let bytes = tokio::time::timeout(MANIFEST_TIMEOUT, response.bytes())
            .await
            .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_TIMEOUT".to_owned())?
            .map_err(|_| "ANTIGRAVITY_CLI_MANIFEST_DOWNLOAD_FAILED".to_owned())?;
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err("ANTIGRAVITY_CLI_MANIFEST_INVALID".to_owned());
        }
        let parsed: ReleaseManifest = serde_json::from_slice(&bytes)
            .map_err(|_| "ANTIGRAVITY_CLI_MANIFEST_INVALID".to_owned())?;
        validate_manifest(&parsed)
    };

    tokio::select! {
        reason = control.interrupted() => Err(reason),
        result = request => result,
    }
}

async fn download_and_hash_payload(
    client: &reqwest::Client,
    url: reqwest::Url,
    expected_sha512: &str,
    payload_path: &Path,
    control: &InstallControl,
) -> Result<(), String> {
    control.check()?;
    let response = tokio::select! {
        reason = control.interrupted() => return Err(reason),
        res = tokio::time::timeout(MANIFEST_TIMEOUT, client.get(url).send()) => {
            res.map_err(|_| "ANTIGRAVITY_CLI_INSTALL_TIMEOUT".to_owned())?
                .map_err(|_| "ANTIGRAVITY_CLI_DOWNLOAD_FAILED".to_owned())?
        }
    };
    if !response.status().is_success() {
        return Err("ANTIGRAVITY_CLI_DOWNLOAD_FAILED".into());
    }
    let total = response.content_length().filter(|len| *len > 0);

    control.update(|status| {
        status.phase = "downloading".to_owned();
        status.received_bytes = 0;
        status.total_bytes = total;
    });

    let mut file = tokio::fs::File::create(payload_path)
        .await
        .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?;
    let mut stream = response.bytes_stream();
    let mut hasher = Sha512::new();
    let mut received: u64 = 0;
    let mut last_reported: u64 = 0;

    loop {
        control.check()?;
        let next = tokio::select! {
            reason = control.interrupted() => return Err(reason),
            chunk = tokio::time::timeout(CHUNK_IDLE_TIMEOUT, stream.next()) => {
                chunk.map_err(|_| "ANTIGRAVITY_CLI_INSTALL_TIMEOUT".to_owned())?
            }
        };
        let Some(chunk) = next else {
            break;
        };
        let bytes = chunk.map_err(|_| "ANTIGRAVITY_CLI_DOWNLOAD_FAILED".to_owned())?;
        received = received.saturating_add(bytes.len() as u64);
        hasher.update(&bytes);
        tokio::io::AsyncWriteExt::write_all(&mut file, &bytes)
            .await
            .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?;

        if received.saturating_sub(last_reported) >= PROGRESS_REPORT_STEP_BYTES {
            last_reported = received;
            control.update(|status| {
                status.received_bytes = received;
            });
        }
    }

    tokio::io::AsyncWriteExt::flush(&mut file)
        .await
        .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?;
    file.sync_all()
        .await
        .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?;
    drop(file);

    control.update(|status| {
        status.received_bytes = received;
        status.phase = "verifying".to_owned();
    });

    let actual_sha512 = format!("{:x}", hasher.finalize());
    if actual_sha512 != expected_sha512 {
        return Err("ANTIGRAVITY_CLI_CHECKSUM_MISMATCH".into());
    }
    Ok(())
}

pub(crate) fn extract_or_copy_binary(
    payload_path: &Path,
    is_tar_gz: bool,
    staged_binary_path: &Path,
    control: &InstallControl,
) -> Result<(), String> {
    control.check()?;
    if !is_tar_gz {
        fs::copy(payload_path, staged_binary_path)
            .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?;
        return Ok(());
    }

    let archive_file =
        File::open(payload_path).map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?;
    let decoder = flate2::read::GzDecoder::new(archive_file);
    let mut archive = tar::Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|_| "ANTIGRAVITY_CLI_ARCHIVE_INVALID".to_owned())?;

    let mut extracted = false;
    for entry in entries {
        control.check()?;
        let entry = entry.map_err(|_| "ANTIGRAVITY_CLI_ARCHIVE_INVALID".to_owned())?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry
            .path()
            .map_err(|_| "ANTIGRAVITY_CLI_ARCHIVE_INVALID".to_owned())?;
        if path.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return Err("ANTIGRAVITY_CLI_ARCHIVE_INVALID".into());
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !matches!(name, "antigravity" | "agy" | "agy.exe") {
            continue;
        }

        if entry.size() > MAX_EXTRACTED_BYTES {
            return Err("ANTIGRAVITY_CLI_ARCHIVE_TOO_LARGE".into());
        }
        let mut out = File::create(staged_binary_path)
            .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?;
        copy_archived_cli(entry, &mut out, control)?;
        out.sync_all()
            .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?;
        extracted = true;
        break;
    }

    if !extracted {
        return Err("ANTIGRAVITY_CLI_ARCHIVE_BINARY_MISSING".into());
    }
    Ok(())
}

fn copy_archived_cli(
    source: impl Read,
    mut out: impl Write,
    control: &InstallControl,
) -> Result<(), String> {
    let mut reader = source.take(MAX_EXTRACTED_BYTES + 1);
    let mut buf = [0u8; 32 * 1024];
    let mut written: u64 = 0;
    loop {
        control.check()?;
        let count = reader
            .read(&mut buf)
            .map_err(|_| "ANTIGRAVITY_CLI_ARCHIVE_INVALID".to_owned())?;
        if count == 0 {
            break;
        }
        written = written.saturating_add(count as u64);
        if written > MAX_EXTRACTED_BYTES {
            return Err("ANTIGRAVITY_CLI_ARCHIVE_TOO_LARGE".into());
        }
        out.write_all(&buf[..count])
            .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?;
    }
    Ok(())
}

fn prepare_executable_permissions(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))
            .map_err(|_| "ANTIGRAVITY_CLI_PERMISSION_DENIED".to_owned())?;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("xattr")
            .args(["-d", "com.apple.quarantine"])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn atomic_publish_binary(staged_sibling: &Path, target_path: &Path) -> Result<(), String> {
    let mut delay = PUBLISH_RENAME_INITIAL_DELAY;
    for attempt in 1..=PUBLISH_RENAME_ATTEMPTS {
        match fs::rename(staged_sibling, target_path) {
            Ok(()) => return Ok(()),
            Err(error) => {
                if attempt == PUBLISH_RENAME_ATTEMPTS {
                    let _ = fs::remove_file(staged_sibling);
                    return Err(if error.kind() == std::io::ErrorKind::PermissionDenied {
                        "ANTIGRAVITY_CLI_PERMISSION_DENIED".to_owned()
                    } else {
                        "ANTIGRAVITY_CLI_INSTALL_IO".to_owned()
                    });
                }
                std::thread::sleep(delay);
                delay = (delay * 2).min(PUBLISH_RENAME_MAX_DELAY);
            }
        }
    }
    Err("ANTIGRAVITY_CLI_INSTALL_IO".into())
}

async fn ensure_resolved_cli_points_to_compatible_binary(installed_path: &Path) {
    let installed_path = installed_path.to_path_buf();
    let needs_override = tokio::task::spawn_blocking(|| {
        let configured = config::get_user_config().antigravity_cli_path;
        let current = find_cli();
        (configured, current)
    })
    .await
    .ok();

    let Some((configured, current)) = needs_override else {
        return;
    };

    let current_compatible = match current.as_deref() {
        Some(path) if path == installed_path => true,
        Some(path) => probe_binary_version(path)
            .await
            .is_ok_and(|(_, ver)| ver >= UNIFIED_LOGIN_MIN_VERSION),
        None => false,
    };
    if current_compatible {
        return;
    }

    // Either an outdated binary earlier on PATH shadowed ~/.local/bin/agy, or an invalid/outdated
    // custom path was saved in config. Point `antigravity_cli_path` to the verified binary so
    // subsequent quota queries immediately use it without requiring shell restart.
    let next_value = if !configured.trim().is_empty() && detect_cli().as_deref() == Some(installed_path.as_path()) {
        String::new()
    } else {
        installed_path.to_string_lossy().into_owned()
    };

    let updated = tokio::task::spawn_blocking(move || {
        config::patch_user_config(move |cfg| {
            cfg.antigravity_cli_path = next_value;
            Ok(())
        })
    })
    .await;
    if matches!(updated, Ok(Ok(_))) {
        crate::modules::t3code_provider_bindings::launch_paths::sync_saved_cli_path(
            "antigravity_cli",
        );
    }
}

async fn execute_install_pipeline(
    slug: &'static str,
    target_path: &Path,
    control: &InstallControl,
) -> Result<(String, PathBuf), String> {
    let lock_file = tokio::task::spawn_blocking(acquire_cross_process_lock)
        .await
        .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())??;

    // Re-check under the exclusive lock so concurrent or just-finished installations never
    // download or overwrite an already-compatible `agy` binary.
    let current = inspect_local_cli(true).await;
    control.check()?;
    if supports_unified(current.installed_version.as_deref()) {
        let version = current
            .installed_version
            .ok_or("ANTIGRAVITY_CLI_PROBE_FAILED")?;
        let path = current
            .resolved_path
            .unwrap_or_else(|| target_path.to_path_buf());
        drop(lock_file);
        return Ok((version, path));
    }

    // Also check if `target_path` itself is already installed & compatible, in case an older
    // binary earlier in PATH or a stale configured path was shadowing it.
    if executable_file(target_path) {
        if let Ok((version, parsed)) = probe_binary_version(target_path).await {
            if parsed >= UNIFIED_LOGIN_MIN_VERSION {
                ensure_resolved_cli_points_to_compatible_binary(target_path).await;
                invalidate_probe_cache();
                drop(lock_file);
                return Ok((version, target_path.to_path_buf()));
            }
        }
    }

    let client = build_http_client()?;
    let (manifest_version, download_url, expected_sha512) =
        fetch_release_manifest(&client, slug, control).await?;

    control.update(|status| {
        status.target_version = Some(manifest_version.clone());
    });

    let temp_dir = tokio::task::spawn_blocking(|| {
        tempfile::Builder::new()
            .prefix("cockpit-agy-install-")
            .tempdir()
    })
    .await
    .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?
    .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())?;

    let is_tar_gz = download_url.path().to_ascii_lowercase().ends_with(".tar.gz");
    let payload_path = temp_dir.path().join(if is_tar_gz {
        "agy.tar.gz"
    } else {
        "agy.bin"
    });
    download_and_hash_payload(
        &client,
        download_url,
        &expected_sha512,
        &payload_path,
        control,
    )
    .await?;

    control.set_phase("installing");
    let target_dir = target_path
        .parent()
        .ok_or_else(|| "ANTIGRAVITY_CLI_INSTALL_DIR_UNAVAILABLE".to_owned())?
        .to_path_buf();
    let sibling_temp = target_dir.join(format!(
        ".agy.cockpit-{}.tmp",
        uuid::Uuid::new_v4().simple()
    ));

    let payload_clone = payload_path.clone();
    let sibling_clone = sibling_temp.clone();
    let control_clone = control.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        fs::create_dir_all(&target_dir)
            .map_err(|_| "ANTIGRAVITY_CLI_PERMISSION_DENIED".to_owned())?;
        let result = (|| {
            extract_or_copy_binary(&payload_clone, is_tar_gz, &sibling_clone, &control_clone)?;
            prepare_executable_permissions(&sibling_clone)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&sibling_clone);
        }
        result
    })
    .await
    .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())??;

    // Verify the newly staged binary runs and reports a compatible version BEFORE replacing
    // any existing binary at `target_path`.
    let verified = match probe_binary_version(&sibling_temp).await {
        Ok((ver, parsed)) if parsed >= UNIFIED_LOGIN_MIN_VERSION && ver == manifest_version => ver,
        Ok(_) => {
            let _ = tokio::fs::remove_file(&sibling_temp).await;
            return Err("ANTIGRAVITY_CLI_VERIFY_OUTDATED".into());
        }
        Err(err) => {
            let _ = tokio::fs::remove_file(&sibling_temp).await;
            return Err(err);
        }
    };

    if let Err(reason) = control.check() {
        let _ = tokio::fs::remove_file(&sibling_temp).await;
        return Err(reason);
    }

    let sibling_publish = sibling_temp.clone();
    let target_publish = target_path.to_path_buf();
    tokio::task::spawn_blocking(move || atomic_publish_binary(&sibling_publish, &target_publish))
        .await
        .map_err(|_| "ANTIGRAVITY_CLI_INSTALL_IO".to_owned())??;

    drop(temp_dir);
    drop(lock_file);

    ensure_resolved_cli_points_to_compatible_binary(target_path).await;
    invalidate_probe_cache();
    Ok((verified, target_path.to_path_buf()))
}

async fn run_install_job(slug: &'static str, target_path: PathBuf, control: InstallControl) {
    let result = execute_install_pipeline(slug, &target_path, &control).await;
    // Verify the executable actually selected by the application, including custom
    // paths which may shadow the newly installed binary.
    let local = inspect_local_cli(true).await;
    let checked = build_base_status(local);
    let result = result.and_then(|_| {
        if checked.unified_ready {
            Ok(())
        } else {
            Err("ANTIGRAVITY_CLI_ACTIVE_PATH_OUTDATED".to_string())
        }
    });
    let (phase, error) = match result {
        Ok(()) => {
            logger::log_info("[Antigravity CLI] active agy verified for unified login");
            ("installed", None)
        }
        Err(error) if error == "ANTIGRAVITY_CLI_INSTALL_CANCELLED" => ("cancelled", None),
        Err(error) => {
            logger::log_warn(&format!("[Antigravity CLI] installation failed: reason={error}"));
            ("failed", Some(error))
        }
    };
    control.update(|status| {
        status.ready = checked.ready;
        status.unified_ready = checked.unified_ready;
        status.state = checked.state;
        status.installed_version = checked.installed_version;
        status.resolved_path = checked.resolved_path;
        status.configured_path = checked.configured_path;
        status.uses_configured_path = checked.uses_configured_path;
        status.phase = phase.to_owned();
        status.error = error;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;

    #[tokio::test]
    async fn download_accepts_payload_over_the_previous_size_limit() {
        use axum::body::{Body, Bytes};
        use axum::http::{header::CONTENT_LENGTH, Response};
        use axum::{routing::get, Router};

        let chunk = Bytes::from(vec![0x42; 1024 * 1024]);
        let chunk_count = 161;
        let content_length = chunk.len() * chunk_count;
        let mut hasher = Sha512::new();
        for _ in 0..chunk_count {
            hasher.update(&chunk);
        }
        let expected = format!("{:x}", hasher.finalize());
        let handler = move || {
            let chunks = std::iter::repeat_n(chunk.clone(), chunk_count)
                .map(Ok::<_, std::convert::Infallible>);
            async move {
                Response::builder()
                    .header(CONTENT_LENGTH, content_length)
                    .body(Body::from_stream(futures_util::stream::iter(chunks)))
                    .unwrap()
            }
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, Router::new().route("/", get(handler)))
                .await
                .unwrap();
        });
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("agy.bin");
        let result = download_and_hash_payload(
            &reqwest::Client::builder().no_proxy().build().unwrap(),
            format!("http://{address}").parse().unwrap(),
            &expected,
            &destination,
            &InstallControl::new("large-download-test".to_owned()),
        )
        .await;
        server.abort();

        result.unwrap();
        assert_eq!(
            fs::metadata(destination).unwrap().len(),
            content_length as u64
        );
    }

    #[test]
    fn quota_ready_versions_can_still_need_a_unified_login_upgrade() {
        for (version, quota, login) in [
            ("1.5.21", false, false), ("1.5.22", true, false),
            ("1.5.25", true, false), ("1.5.27", true, false),
            ("1.5.28", true, true), ("1.6.1", true, true),
        ] {
            let ready = parse_cli_version(version.as_bytes()).unwrap().1 >= MINIMUM_VERSION;
            let status = build_base_status(LocalCliSnapshot {
                configured_path: None, uses_configured_path: false, resolved_path: None,
                ready, state: if ready { "ready" } else { "outdated" }.into(),
                installed_version: Some(version.into()),
            });
            assert_eq!(status.ready, quota);
            assert_eq!(status.unified_ready, login);
            assert_eq!(status.phase == "installed", login);
        }
        assert!(!supports_unified(None));
    }

    #[test]
    fn manifest_validation_enforces_https_allowed_hosts_sha512_and_minimum_version() {
        let valid_sha = "a".repeat(128);
        let ok = ReleaseManifest {
            version: "1.5.28".into(),
            url: "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.5.28/cli.tar.gz".into(),
            sha512: valid_sha.clone(),
        };
        let (ver, _, sha) = validate_manifest(&ok).expect("valid manifest");
        assert_eq!(ver, "1.5.28");
        assert_eq!(sha, valid_sha);

        let outdated = ReleaseManifest {
            version: "1.5.27".into(),
            ..ok.clone()
        };
        assert_eq!(
            validate_manifest(&outdated).unwrap_err(),
            "ANTIGRAVITY_CLI_MANIFEST_OUTDATED"
        );

        let untrusted = ReleaseManifest {
            url: "https://evil.example.com/agy.tar.gz".into(),
            ..ok.clone()
        };
        assert_eq!(
            validate_manifest(&untrusted).unwrap_err(),
            "ANTIGRAVITY_CLI_UNTRUSTED_DOWNLOAD_HOST"
        );

        let http_downgrade = ReleaseManifest {
            url: "http://storage.googleapis.com/agy.tar.gz".into(),
            ..ok.clone()
        };
        assert_eq!(
            validate_manifest(&http_downgrade).unwrap_err(),
            "ANTIGRAVITY_CLI_MANIFEST_INVALID"
        );

        let bad_sha = ReleaseManifest {
            sha512: "deadbeef".into(),
            ..ok
        };
        assert_eq!(
            validate_manifest(&bad_sha).unwrap_err(),
            "ANTIGRAVITY_CLI_MANIFEST_INVALID"
        );
    }

    #[test]
    fn archive_accepts_large_official_cli_binaries_and_stops_at_the_limit() {
        // Stream the macOS arm64 1.5.29 and 1.5.30 sizes without staging hundreds of MiB.
        let control = InstallControl::new("archive-size".into());
        let copy =
            |size| copy_archived_cli(std::io::repeat(0).take(size), std::io::sink(), &control);
        copy(275_538_896).unwrap();
        copy(278_092_704).unwrap();
        copy(MAX_EXTRACTED_BYTES).unwrap();
        assert_eq!(
            copy(MAX_EXTRACTED_BYTES + 1).unwrap_err(),
            "ANTIGRAVITY_CLI_ARCHIVE_TOO_LARGE"
        );
    }

    #[test]
    fn oversized_cli_header_is_rejected_before_creating_the_staged_file() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("cli.tar.gz");
        let staged = dir.path().join("staged-agy");
        let mut header = tar::Header::new_gnu();
        header.set_path("antigravity").unwrap();
        header.set_size(MAX_EXTRACTED_BYTES + 1);
        header.set_cksum();
        let mut encoder = GzEncoder::new(File::create(&archive).unwrap(), Compression::fast());
        encoder.write_all(header.as_bytes()).unwrap();
        encoder.finish().unwrap();

        let control = InstallControl::new("oversized-header".into());
        assert_eq!(
            extract_or_copy_binary(&archive, true, &staged, &control).unwrap_err(),
            "ANTIGRAVITY_CLI_ARCHIVE_TOO_LARGE"
        );
        assert!(!staged.exists());
    }

    #[test]
    fn tar_gz_extraction_extracts_antigravity_binary_and_honors_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let archive_path = dir.path().join("cli.tar.gz");
        {
            let file = File::create(&archive_path).unwrap();
            let encoder = GzEncoder::new(file, Compression::default());
            let mut builder = tar::Builder::new(encoder);
            let payload = b"#!/bin/sh\necho 1.5.24\n";
            let mut header = tar::Header::new_gnu();
            header.set_size(payload.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, "antigravity", &payload[..])
                .unwrap();
            builder.into_inner().unwrap().finish().unwrap();
        }

        let staged = dir.path().join("staged-agy");
        let active = InstallControl::new("job-1".into());
        extract_or_copy_binary(&archive_path, true, &staged, &active).unwrap();
        assert_eq!(
            fs::read_to_string(&staged).unwrap(),
            "#!/bin/sh\necho 1.5.24\n"
        );

        let cancelled = InstallControl::for_test_cancelled();
        assert_eq!(
            extract_or_copy_binary(&archive_path, true, &staged, &cancelled).unwrap_err(),
            "ANTIGRAVITY_CLI_INSTALL_CANCELLED"
        );

        let timed_out = InstallControl::for_test_timed_out();
        assert_eq!(
            extract_or_copy_binary(&archive_path, true, &staged, &timed_out).unwrap_err(),
            "ANTIGRAVITY_CLI_INSTALL_TIMEOUT"
        );
    }

    #[test]
    fn cross_process_file_lock_rejects_second_concurrent_holder_immediately() {
        let dir = tempfile::tempdir().unwrap();
        let lock_path = dir.path().join("antigravity-cli-install.lock");
        let first = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
            .unwrap();
        first.try_lock_exclusive().unwrap();

        let second = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
            .unwrap();
        assert!(
            second.try_lock_exclusive().is_err(),
            "concurrent lock acquisition must fail immediately without blocking"
        );
        drop(first);
        second
            .try_lock_exclusive()
            .expect("lock becomes available once first holder drops");
    }

    #[test]
    fn atomic_publish_replaces_existing_file_without_leaving_temp_artifact() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("agy");
        let sibling = dir.path().join(".agy.cockpit-test.tmp");
        fs::write(&target, b"old-binary").unwrap();
        fs::write(&sibling, b"new-binary").unwrap();

        atomic_publish_binary(&sibling, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new-binary");
        assert!(!sibling.exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn version_probe_parses_valid_output_and_times_out_cleanly_on_hung_process() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();

        let good = dir.path().join("agy-good");
        fs::write(&good, b"#!/bin/sh\necho 'agy v1.5.24'\n").unwrap();
        fs::set_permissions(&good, fs::Permissions::from_mode(0o755)).unwrap();
        let (ver, tuple) = probe_binary_version(&good).await.unwrap();
        assert_eq!(ver, "1.5.24");
        assert_eq!(tuple, (1, 5, 24));

        let hung = dir.path().join("agy-hung");
        fs::write(&hung, b"#!/bin/sh\nsleep 30\n").unwrap();
        fs::set_permissions(&hung, fs::Permissions::from_mode(0o755)).unwrap();
        let started = Instant::now();
        let err = probe_binary_version(&hung).await.unwrap_err();
        assert_eq!(err, "ANTIGRAVITY_CLI_PROBE_TIMEOUT");
        assert!(started.elapsed() < VERSION_PROBE_TIMEOUT + Duration::from_secs(2));
    }
}
