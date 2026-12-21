//! A grant exists only while the matching foreground desktop login is live.
//! The browser cannot supply an account ID, a file path, a URL or a TOTP seed.
use super::super::codex_oauth::{self, SavedLogin, LOGIN_SURFACE};
use super::pipe;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::{atomic::Ordering, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

const DENIED: &[u8] = br#"{"ok":false,"error":"inactive"}"#;
const WAIT: &[u8] = br#"{"ok":false,"error":"rollover"}"#;
const EXPIRES: Duration = Duration::from_secs(120);
const CLAIM: Duration = Duration::from_secs(25);
static ACTIVE: Mutex<Option<Grant>> = Mutex::new(None);

#[derive(Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Request {
    // Older workers requested fields on detection. Do not let one claim a click-only launch.
    BeginClickSession {
        digest: String,
        incognito: bool,
    },
    GetField {
        step: Step,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        visible_email: Option<String>,
    },
    Cancel {},
}

#[derive(Serialize, Deserialize, Copy, Clone, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Step {
    Email,
    Password,
    Totp,
}

struct Grant {
    login: String,
    choice: SavedLogin,
    digest: String,
    incognito: bool,
    created: Instant,
    surface: u64,
    channel: Option<String>,
    previous: Option<Step>,
}

impl Grant {
    fn claim(&mut self, channel: &str, digest: &str, incognito: bool) -> bool {
        if self.channel.is_some()
            || self.incognito != incognito
            || self.digest != digest
            || self.created.elapsed() >= CLAIM
        {
            return false;
        }
        self.channel = Some(channel.to_owned());
        true
    }

    fn next(&self, channel: &str, step: Step, visible_email: Option<&str>) -> bool {
        if self.channel.as_deref() != Some(channel)
            || visible_email
                .is_some_and(|email| !self.choice.email.eq_ignore_ascii_case(email.trim()))
        {
            return false;
        }
        match (self.previous, step) {
            (None, Step::Email)
            | (Some(Step::Email), Step::Password)
            | (Some(Step::Password), Step::Totp) => true,
            (None, Step::Password) => visible_email.is_some(),
            _ => false,
        }
    }

    fn live(&self) -> bool {
        self.created.elapsed() < EXPIRES && self.surface == LOGIN_SURFACE.load(Ordering::Acquire)
    }

    fn current(&self) -> bool {
        self.live()
            && codex_oauth::saved_browser_choice(&self.login)
                .is_ok_and(|(choice, _)| choice.as_ref() == Some(&self.choice))
            && self.live()
    }
}

pub(crate) fn arm(
    login_id: &str,
    choice: &SavedLogin,
    link: &Url,
    incognito: bool,
    surface: u64,
) -> Result<(), String> {
    const ERROR: &str = "AUTHORIZATION_BROWSER_OPEN_FAILED";
    pipe::listen(dispatch).map_err(|_| ERROR)?;
    let mut slot = ACTIVE.lock().map_err(|_| ERROR)?;
    if surface != LOGIN_SURFACE.load(Ordering::Acquire) {
        return Err(ERROR.into());
    }
    *slot = Some(Grant {
        login: login_id.to_owned(),
        choice: choice.clone(),
        digest: format!("{:x}", Sha256::digest(link.as_str().as_bytes())),
        incognito,
        surface,
        created: Instant::now(),
        channel: None,
        previous: None,
    });
    Ok(())
}

// The existing callback loop polls this only for its own live OAuth request.
// Retire an unused grant exactly once. A connected session may keep filling
// after the initial connection deadline, including while waiting for a new code.
fn take_missed_connection(slot: &mut Option<Grant>, login: &str) -> Option<u64> {
    let grant = slot.as_ref()?;
    if grant.login != login
        || grant.channel.is_some()
        || grant.created.elapsed() < CLAIM
        || !grant.live()
    {
        return None;
    }
    slot.take().map(|grant| grant.surface)
}

pub(crate) fn missed_connection(login: &str) -> Option<u64> {
    let mut active = ACTIVE.lock().ok()?;
    take_missed_connection(&mut active, login)
}

pub(crate) fn revoke(surface: u64) {
    let _ = LOGIN_SURFACE.compare_exchange(
        surface,
        surface.wrapping_add(1),
        Ordering::AcqRel,
        Ordering::Acquire,
    );
    if let Ok(mut slot) = ACTIVE.lock() {
        if slot.as_ref().is_some_and(|grant| grant.surface == surface) {
            *slot = None;
        }
    }
}

// Each native port gets an independent random identifier. It never leaves the
// two local processes. A second native connection cannot pick up a claimed grant.
pub(super) struct Port(String);
impl Port {
    pub(super) fn new() -> Self {
        Self(Uuid::new_v4().to_string())
    }

    pub(super) fn send(&self, request: Request) -> Vec<u8> {
        let Ok(bytes) = serde_json::to_vec(&(&self.0, request)) else {
            return DENIED.to_vec();
        };
        pipe::exchange(&Zeroizing::new(bytes)).unwrap_or_else(|_| DENIED.to_vec())
    }
}

impl Drop for Port {
    fn drop(&mut self) {
        let _ = self.send(Request::Cancel {});
    }
}

fn epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn dispatch(bytes: &[u8]) -> Vec<u8> {
    handle(bytes).unwrap_or_else(|| DENIED.to_vec())
}

fn handle(bytes: &[u8]) -> Option<Vec<u8>> {
    let (channel, request): (&str, Request) = serde_json::from_slice(bytes).ok()?;
    Uuid::parse_str(channel).ok()?;
    // Never hold the grant mutex while taking an OAuth or storage lock.
    let mut slot = ACTIVE.lock().ok()?;
    if !slot.as_ref()?.live() {
        *slot = None;
        return None;
    }
    let mut grant = slot.take()?;
    drop(slot);
    let mut keep = true;
    let result = match request {
        Request::BeginClickSession { digest, incognito } => {
            if !grant.claim(channel, &digest, incognito) {
                None
            } else if grant.current() {
                Some(
                    serde_json::to_vec(&serde_json::json!({
                        "ok": true, "protocol": 2, "email": grant.choice.email
                    }))
                    .ok()?,
                )
            } else {
                return None;
            }
        }
        Request::Cancel {} => {
            if grant.channel.as_deref() == Some(channel) {
                return Some(br#"{"ok":true}"#.to_vec());
            }
            None
        }
        Request::GetField {
            step,
            visible_email,
        } => {
            if grant.channel.as_deref() != Some(channel) {
                None
            } else if !grant.next(channel, step, visible_email.as_deref()) || !grant.current() {
                return None;
            } else {
                let name = match step {
                    Step::Email => "email",
                    Step::Password => "password",
                    Step::Totp => "totp",
                };
                let before = epoch();
                let value = codex_oauth::login_menu::selected_field(&grant.choice, name);
                if !grant.current() {
                    return None;
                }
                let now = epoch();
                match value {
                    Err("rollover") if step == Step::Totp => Some(WAIT.to_vec()),
                    Ok(_) if step == Step::Totp && (now / 30 != before / 30 || now % 30 >= 27) => {
                        Some(WAIT.to_vec())
                    }
                    Ok(value) if !value.is_empty() => {
                        #[derive(Serialize)]
                        struct Field<'a> {
                            ok: bool,
                            value: &'a str,
                        }
                        let bytes = serde_json::to_vec(&Field {
                            ok: true,
                            value: &value,
                        })
                        .ok()?;
                        grant.previous = Some(step);
                        keep = step != Step::Totp;
                        Some(bytes)
                    }
                    _ => return None,
                }
            }
        }
    };
    let mut slot = ACTIVE.lock().ok()?;
    if slot.is_some() || !grant.live() {
        return None;
    }
    if keep {
        *slot = Some(grant);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn selection() -> Grant {
        Grant {
            login: "fixture".into(),
            choice: SavedLogin {
                id: "a".into(),
                email: "a@example.invalid".into(),
            },
            digest: "launch".into(),
            incognito: true,
            created: Instant::now(),
            surface: LOGIN_SURFACE.load(Ordering::Acquire),
            channel: None,
            previous: None,
        }
    }

    #[test]
    fn only_one_port_can_claim_the_matching_launch_and_mode() {
        let mut flow = selection();
        assert!(!flow.claim("one", "launch", false));
        assert!(!flow.claim("one", "other", true));
        assert!(flow.claim("first", "launch", true));
        assert!(!flow.claim("another", "launch", true));
        assert!(!flow.next("another", Step::Email, None));
        flow.created -= EXPIRES;
        assert!(!flow.live());
        let mut old = selection();
        old.created -= CLAIM;
        assert!(!old.claim("first", "launch", true));
    }

    #[test]
    fn missing_extension_reports_only_the_current_unclaimed_launch_once() {
        let mut pending = Some(selection());
        assert_eq!(take_missed_connection(&mut pending, "fixture"), None);
        let launch = pending.as_ref().unwrap().surface;
        pending.as_mut().unwrap().created -= CLAIM;
        assert_eq!(take_missed_connection(&mut pending, "other"), None);
        assert_eq!(
            take_missed_connection(&mut pending, "fixture"),
            Some(launch)
        );
        assert_eq!(take_missed_connection(&mut pending, "fixture"), None);
        let mut connected = selection();
        assert!(connected.claim("first", "launch", true));
        connected.created -= CLAIM;
        let mut pending = Some(connected);
        assert_eq!(take_missed_connection(&mut pending, "fixture"), None);
        assert!(pending.unwrap().next("first", Step::Email, None));
        let mut replaced = selection();
        replaced.surface = replaced.surface.wrapping_sub(1);
        replaced.created -= CLAIM;
        assert_eq!(take_missed_connection(&mut Some(replaced), "fixture"), None);
    }

    #[test]
    fn order_is_monotonic_and_a_skipped_address_requires_visible_identity() {
        let mut flow = selection();
        assert!(flow.claim("one", "launch", true));
        assert!(!flow.next("one", Step::Password, None));
        assert!(!flow.next("one", Step::Totp, Some("a@example.invalid")));
        assert!(flow.next("one", Step::Password, Some("A@example.invalid")));
        assert!(flow.next("one", Step::Email, None));
        flow.previous = Some(Step::Email);
        assert!(!flow.next("one", Step::Email, None));
        assert!(!flow.next("one", Step::Password, Some("b@example.invalid")));
        assert!(flow.next("one", Step::Password, None));
        flow.previous = Some(Step::Password);
        assert!(!flow.next("one", Step::Password, None));
        assert!(flow.next("one", Step::Totp, None));
    }

    #[test]
    fn requests_cannot_choose_a_record_or_a_secret() {
        for request in [
            r#"{"action":"get_field","step":"secret"}"#,
            r#"{"action":"get_field","step":"password","id":"other"}"#,
            r#"{"action":"get_field","step":"password","channel":"x"}"#,
            r#"{"action":"session_status","digest":"abc","incognito":false}"#,
            r#"{"action":"begin_click_session","digest":"abc"}"#,
        ] {
            assert!(serde_json::from_str::<Request>(request).is_err());
        }
    }
}
