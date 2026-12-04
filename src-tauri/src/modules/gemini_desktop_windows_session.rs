use crate::models::gemini_desktop::GeminiDesktopSessionStatus as Status;

const STARTUP: &str = "Starting Gemini v";

fn startup_tail(log: &str) -> Option<(&str, &str)> {
    let offset = log.rfind(STARTUP)?;
    let line_start = log[..offset].rfind('\n').map_or(0, |offset| offset + 1);
    log[line_start..].split_once('\n')
}

fn new_session_status(log: &str, previous_start: Option<&str>) -> Option<Status> {
    let (start, lines) = startup_tail(log)?;
    if previous_start == Some(start) {
        return None;
    }

    let mut exchanged = false;
    let mut status = None;
    for line in lines.lines() {
        if line.contains("Exchanging sign-in cookies") {
            exchanged = false;
            status = None;
        } else if line.contains("Exchanged sign-in cookies") {
            exchanged = true;
        } else if exchanged && line.contains("Hidden cookie exchange committed landing URL") {
            status = Some(Status::Established);
        } else if line.contains("Failed to exchange cookies. HTTP code:")
            || line.contains("startCookieExchange returned non-OK status:")
            || line.contains("Hidden cookie exchange navigation failed")
        {
            exchanged = false;
            status = Some(Status::Rejected);
        }
    }
    status
}

#[cfg(target_os = "windows")]
mod runtime {
    use super::{new_session_status, startup_tail, Status};
    use std::{
        fs::File,
        io::{ErrorKind, Read, Seek, SeekFrom},
        path::{Path, PathBuf},
        time::{Duration, Instant},
    };

    const LOG_TAIL_BYTES: u64 = 192 * 1024;
    const OBSERVE_DEADLINE: Duration = Duration::from_secs(16);

    pub(crate) struct Observation {
        log_path: PathBuf,
        previous_start: Option<String>,
    }

    fn read_tail(path: &Path) -> std::io::Result<String> {
        let mut file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(String::new()),
            Err(error) => return Err(error),
        };
        let offset = file.metadata()?.len().saturating_sub(LOG_TAIL_BYTES);
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::new();
        file.take(LOG_TAIL_BYTES).read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub(crate) async fn before_launch() -> Option<Observation> {
        tokio::task::spawn_blocking(|| {
            let app = super::super::native::app_path()?;
            let log_path = app.parent()?.join("logs").join("gemini.log");
            let previous = read_tail(&log_path).ok()?;
            let previous_start = startup_tail(&previous).map(|(start, _)| start.to_owned());
            Some(Observation {
                log_path,
                previous_start,
            })
        })
        .await
        .ok()
        .flatten()
    }

    pub(crate) async fn wait(observation: Option<Observation>) -> Status {
        let Some(observation) = observation else {
            return Status::Unconfirmed;
        };
        let result = tokio::task::spawn_blocking(move || {
            let deadline = Instant::now() + OBSERVE_DEADLINE;
            while Instant::now() < deadline {
                if let Ok(log) = read_tail(&observation.log_path) {
                    if let Some(status) =
                        new_session_status(&log, observation.previous_start.as_deref())
                    {
                        return status;
                    }
                }
                std::thread::sleep(Duration::from_millis(400));
            }
            Status::Unconfirmed
        });
        tokio::time::timeout(OBSERVE_DEADLINE + Duration::from_secs(1), result)
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or(Status::Unconfirmed)
    }
}

#[cfg(target_os = "windows")]
pub(crate) use runtime::{before_launch, wait};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_the_reported_http_400_as_a_rejected_windows_session() {
        let log = "1 Starting Gemini v1.21.1 PROD\n                   ArgoLib::Initialize\n                   Loaded account config file\n                   Exchanging sign-in cookies\n                   Failed to exchange cookies. HTTP code: 400\n                   startCookieExchange returned non-OK status: 13\n";
        assert_eq!(new_session_status(log, None), Some(Status::Rejected));
    }

    #[test]
    fn a_prior_startup_or_token_refresh_does_not_confirm_a_new_session() {
        let success = "1 Starting Gemini v1.21.1 PROD\n                       Exchanged sign-in cookies, expires in 3600s\n                       Hidden cookie exchange committed landing URL\n";
        let (previous, _) = startup_tail(success).unwrap();
        assert_eq!(new_session_status(success, Some(previous)), None);
        let launched = format!("{success}2 Starting Gemini v1.21.1 PROD\nLoaded account config file\nExchanged sign-in cookies\n");
        assert_eq!(new_session_status(&launched, Some(previous)), None);
        let established = format!("{launched}Hidden cookie exchange committed landing URL\n");
        assert_eq!(
            new_session_status(&established, Some(previous)),
            Some(Status::Established)
        );
    }
}
