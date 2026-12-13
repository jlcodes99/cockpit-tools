//! The status line uses the last completed profile read. Filesystem waits never
//! stall a heartbeat and a blocked worker never queues another profile read.
use super::*;
use std::io::{self, Read};
use std::time::SystemTime;

const PROFILE_FILE_LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FileStamp {
    len: u64,
    pub(super) modified: SystemTime,
    #[cfg(unix)]
    change: (u64, i64, i64),
}

pub(super) fn file_stamp(path: &Path) -> io::Result<Option<FileStamp>> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "profile path is not a regular file",
        ));
    }
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    Ok(Some(FileStamp {
        len: metadata.len(),
        modified: metadata.modified()?,
        #[cfg(unix)]
        change: (metadata.ino(), metadata.ctime(), metadata.ctime_nsec()),
    }))
}

pub(super) fn read_profile_file(path: &Path) -> io::Result<Vec<u8>> {
    // Check first so an unexpected FIFO is never opened as a profile file.
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "profile path is not a regular file",
        ));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > PROFILE_FILE_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "profile file exceeds read budget",
        ));
    }
    let mut contents = Vec::with_capacity(metadata.len() as usize);
    file.take(PROFILE_FILE_LIMIT + 1)
        .read_to_end(&mut contents)?;
    if contents.len() as u64 > PROFILE_FILE_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "profile file exceeds read budget",
        ));
    }
    Ok(contents)
}

#[derive(Default)]
pub(super) struct LaunchedProfile {
    pub gateway: Option<ProfileGatewayConfig>,
    pub selected_model: Option<String>,
}

pub(super) fn read_profile(profile_dir: &Path) -> io::Result<LaunchedProfile> {
    let config_path = profile_dir.join("config.toml");
    let config = match read_profile_file(&config_path) {
        Ok(config) => config,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(LaunchedProfile::default())
        }
        Err(error) => return Err(error),
    };
    let config_text = std::str::from_utf8(&config).map_err(io::Error::other)?;
    let document = config_text.parse::<Document>().map_err(io::Error::other)?;
    let gateway = gateway_from_config(profile_dir, config_text, &document);
    let selected_model = document
        .get("model")
        .and_then(|item| item.as_str())
        .and_then(normalize_injection_model_slug);
    Ok(LaunchedProfile {
        gateway,
        selected_model,
    })
}

fn gateway_from_config(
    profile_dir: &Path,
    text: &str,
    document: &Document,
) -> Option<ProfileGatewayConfig> {
    let provider_id = document.get("model_provider")?.as_str()?.trim();
    let provider = document
        .get("model_providers")?
        .as_table()?
        .get(provider_id)?
        .as_table()?;
    let base_url = provider.get("base_url")?.as_str()?.trim().to_owned();
    let api_key = provider
        .get("experimental_bearer_token")
        .and_then(|item| item.as_str())
        .or_else(|| provider.get("api_key").and_then(|item| item.as_str()))
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            let bytes = read_profile_file(&profile_dir.join("auth.json")).ok()?;
            let auth = serde_json::from_slice::<Value>(&bytes).ok()?;
            auth["OPENAI_API_KEY"]
                .as_str()
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .map(str::to_owned)
        })?;
    let provider_name = provider
        .get("name")
        .and_then(|item| item.as_str())
        .unwrap_or(provider_id)
        .trim()
        .to_owned();
    Some(ProfileGatewayConfig {
        base_url,
        api_key,
        provider_name,
        managed_voice: codex_local_access::has_managed_voice_gateway_config(text),
    })
}

type Inputs = (Option<FileStamp>, Option<FileStamp>);
type Worker = tokio::task::JoinHandle<io::Result<Option<(Inputs, LaunchedProfile)>>>;

pub(super) struct ProfilePoller {
    profile: PathBuf,
    previous: Option<Inputs>,
    latest: LaunchedProfile,
    running: Option<Worker>,
}

impl ProfilePoller {
    pub fn new(profile: &Path) -> Self {
        Self {
            profile: profile.to_path_buf(),
            previous: None,
            latest: LaunchedProfile::default(),
            running: None,
        }
    }

    pub async fn tick(&mut self) -> &LaunchedProfile {
        if self.running.as_ref().is_some_and(|job| job.is_finished()) {
            if let Some(job) = self.running.take() {
                if let Ok(result) = job.await {
                    match result {
                        Ok(Some((stamp, config))) => {
                            self.previous = Some(stamp);
                            self.latest = config;
                        }
                        Ok(None) => {}
                        Err(_) => {
                            // A transient parse or read error should not replace
                            // the last completed display state. Do not log file contents.
                        }
                    }
                }
            }
        }
        if self.running.is_none() {
            let path = self.profile.clone();
            let previous = self.previous.clone();
            self.running = Some(tokio::task::spawn_blocking(move || {
                load_if_changed(&path, previous.as_ref())
            }));
        }
        &self.latest
    }
}

fn load_if_changed(
    path: &Path,
    previous: Option<&Inputs>,
) -> io::Result<Option<(Inputs, LaunchedProfile)>> {
    let stamps = || {
        Ok::<_, io::Error>((
            file_stamp(&path.join("config.toml"))?,
            file_stamp(&path.join("auth.json")).ok().flatten(),
        ))
    };
    let current = stamps()?;
    if previous == Some(&current) {
        return Ok(None);
    }
    let config = read_profile(path)?;
    if current != stamps()? {
        return Ok(None);
    }
    Ok(Some((current, config)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_snapshot_reuses_stamps_and_picks_up_model_and_auth_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let config = path.join("config.toml");
        let auth = path.join("auth.json");
        let toml = "model = \"gpt-5.6-sol\"\nmodel_provider = \"test\"\n[model_providers.test]\nbase_url = \"http://127.0.0.1:1/v1\"\n";
        fs::write(&config, toml).unwrap();
        fs::write(&auth, r#"{"OPENAI_API_KEY":"fixture-old"}"#).unwrap();
        let (stamp, first) = load_if_changed(path, None).unwrap().unwrap();
        assert_eq!(first.selected_model.as_deref(), Some("gpt-5.6-sol"));
        assert_eq!(first.gateway.unwrap().api_key, "fixture-old");
        assert!(load_if_changed(path, Some(&stamp)).unwrap().is_none());
        fs::write(&auth, r#"{"OPENAI_API_KEY":"fixture-rotated"}"#).unwrap();
        let (stamp, next) = load_if_changed(path, Some(&stamp)).unwrap().unwrap();
        assert_eq!(next.gateway.unwrap().api_key, "fixture-rotated");
        fs::write(&auth, "{truncated fixture").unwrap();
        let (stamp, next) = load_if_changed(path, Some(&stamp)).unwrap().unwrap();
        assert_eq!(next.selected_model.as_deref(), Some("gpt-5.6-sol"));
        assert!(next.gateway.is_none());
        fs::remove_file(&config).unwrap();
        let (_, next) = load_if_changed(path, Some(&stamp)).unwrap().unwrap();
        assert!(next.gateway.is_none());
        assert!(next.selected_model.is_none());
    }
}
