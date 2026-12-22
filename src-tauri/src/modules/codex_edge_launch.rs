//! Edge can start navigating before its extension has registered webRequest.
//! Stage the launch on the existing loopback listener. The page contains no
//! address or account data, and cannot choose the redirect destination.
use std::time::{Duration, Instant};
use tiny_http::{Header, Method, Request, Response};
use uuid::Uuid;

#[cfg(windows)]
use super::{browser, SavedLogin, LOGIN_SURFACE, OAUTH_STATE};
#[cfg(windows)]
use std::sync::{atomic::Ordering, Mutex};
#[cfg(windows)]
use url::Url;

pub(super) const PREFIX: &str = "/auth/edge/";
// Leave enough time for Edge to show its developer-mode notice and for the user
// to return focus before the one-use launch is consumed. This does not
// extend the native host claim or the subsequent autofill session.
const TIMEOUT: Duration = Duration::from_secs(180);
const PAGE: &str = r#"<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Cockpit · 正在打开登录页</title>
<style>
:root{color-scheme:light dark;font:1rem/1.6 system-ui,sans-serif}
body{display:grid;place-items:center;margin:0;min-height:100vh;text-align:center}
main{padding:2rem;max-width:32rem}h1{font-size:1.4rem}p{margin:1rem auto}
button{font:inherit;font-weight:600;padding:.55rem 1.4rem;border:0;border-radius:.6rem;background:#155acb;color:white;cursor:pointer}
button:focus-visible{outline:3px solid CanvasText;outline-offset:4px}
small{display:block;margin-top:1rem;font-variant-numeric:tabular-nums}
</style>
<main><h1>正在打开登录页…</h1><p role="status">请保持此标签页在前台。如果 Edge 显示提示，请先处理提示，再回到此页。</p>
<button type="button" hidden>继续登录</button><small></small></main>
<script>
// The desktop supplies the unused part of the original ticket lifetime.
const remaining = __REMAINING_MS__;
const start = performance.now();
const zh = navigator.language.toLowerCase().startsWith('zh');
const title = document.querySelector('h1');
const statusText = document.querySelector('p');
const budget = document.querySelector('small');
const resume = document.querySelector('button');
let finished = false;
let timer, focusedSince, lastSecond;
if (!zh) {
  document.documentElement.lang = 'en';
  document.title = 'Cockpit · Opening sign-in';
  title.textContent = 'Opening sign-in…';
  statusText.textContent = 'Keep this tab in front. If Edge shows a prompt, handle it and return here.';
  resume.textContent = 'Continue sign-in';
}
function advance(explicit = false) {
  if (finished) return;
  clearTimeout(timer);
  const now = performance.now();
  const elapsed = now - start;
  const left = remaining - elapsed;
  if (left <= 0) {
    finished = true;
    document.querySelector('main').textContent = zh ? '本次打开已超时，请回到 Cockpit 重新打开。' : 'This request timed out. Reopen sign-in from Cockpit.';
    return;
  }
  const visible = !document.hidden;
  const focused = visible && document.hasFocus();
  if (!focused) focusedSince = undefined;
  else if (focusedSince === undefined) focusedSince = now;

  // Edge chrome can take focus several seconds after a cold start. After a
  // prompt, allow focus to settle before spending the one-use launch.
  if (visible && elapsed >= 6000 && (explicit || (focused && now - focusedSince >= 400))) {
    finished = true;
    resume.hidden = true;
    title.textContent = zh ? '正在打开登录页…' : 'Opening sign-in…';
    statusText.textContent = zh ? '请保持此标签页在前台。' : 'Keep this tab in front.';
    budget.textContent = '';
    location.replace('continue');
    return;
  }
  if (visible && !focused && elapsed >= 6000 && resume.hidden) {
    title.textContent = zh ? '请先处理 Edge 的提示' : 'Return to the page after any Edge prompt';
    statusText.textContent = zh ? '回到此页会自动继续。如果提示已消失但页面仍在等待，请点「继续登录」。无需刷新或重选账号。' : 'Sign-in resumes when you return. If the prompt is gone and you are still here, select Continue sign-in. No refresh is needed.';
    resume.hidden = false;
  }
  const seconds = Math.ceil(left / 1000);
  if (!resume.hidden && seconds !== lastSecond) {
    lastSecond = seconds;
    budget.textContent = zh ? '本次请求剩余 ' + seconds + ' 秒' : 'Request expires in ' + seconds + ' s';
  }
  timer = setTimeout(advance, Math.min(200, left));
}
// A real click or keyboard activation can arrive before Edge reports document
// focus again. It only opens the fixed continuation. The extension still checks
// foreground, window, tab, account and origin separately before any fill.
resume.onclick = event => {
  if (!resume.hidden && !document.hidden && event.isTrusted && navigator.userActivation.isActive) advance(true);
};
window.addEventListener('blur', () => { focusedSince = undefined; });
window.addEventListener('focus', () => advance());
window.addEventListener('pageshow', () => advance());
document.addEventListener('visibilitychange', () => advance());
advance();
</script></html>"#;
const EXPIRED: &str = "<!doctype html><meta charset=utf-8><p>本次打开已失效，请回到 Cockpit 重新打开。</p><p>This request expired. Reopen sign-in from Cockpit.</p>";

struct Ticket {
    login: String,
    surface: u64,
    path: String,
    created: Instant,
    opened: bool,
    private: bool,
}

impl Ticket {
    fn new(login: &str, surface: u64, private: bool) -> Self {
        Self {
            login: login.to_owned(),
            surface,
            private,
            path: format!("{PREFIX}{}/", Uuid::new_v4().simple()),
            created: Instant::now(),
            opened: false,
        }
    }

    fn valid(&self, login: &str, surface: u64) -> bool {
        self.login == login && self.surface == surface && self.created.elapsed() < TIMEOUT
    }
}

#[cfg(windows)]
static PENDING: Mutex<Option<Ticket>> = Mutex::new(None);

#[cfg(windows)]
pub(crate) fn prepare(
    login: &str,
    choice: &SavedLogin,
    surface: u64,
    private: bool,
) -> Result<Url, String> {
    let invalid = "CODEX_PRIVATE_BROWSER_SESSION_INVALID";
    let port = {
        let state = OAUTH_STATE.lock().map_err(|_| invalid)?;
        let session = state.as_ref().ok_or(invalid)?;
        super::browser_authorization_url(session, login)?;
        if session.saved_login.as_ref() != Some(choice) {
            return Err(invalid.into());
        }
        if !matches!(
            session.port,
            super::OAUTH_CALLBACK_PORT | super::OAUTH_FALLBACK_CALLBACK_PORT
        ) {
            return Err(invalid.into());
        }
        session.port
    };
    let mut pending = PENDING.lock().map_err(|_| invalid)?;
    if surface != LOGIN_SURFACE.load(Ordering::Acquire) {
        return Err(invalid.into());
    }
    let ticket = Ticket::new(login, surface, private);
    let url =
        Url::parse(&format!("http://127.0.0.1:{port}{}", ticket.path)).map_err(|_| invalid)?;
    *pending = Some(ticket);
    Ok(url)
}

#[cfg(windows)]
pub(crate) fn open(url: &Url, private: bool) -> Result<(), String> {
    if private {
        super::open_windows_private_browser(url.as_str(), Some("edge")).map(|_| ())
    } else {
        browser::open_browser("edge", url)
    }
}

// A page visit and its same-origin continuation must both be top-level
// navigations. Never treat a prefetch, iframe, form POST or callback as a start.
fn document(request: &Request, port: u16, site: &str) -> bool {
    let exact = |key: &'static str, value: &str| {
        let mut all = request.headers().iter().filter(|h| h.field.equiv(key));
        all.next().is_some_and(|h| h.value.as_str() == value) && all.next().is_none()
    };
    request.method() == &Method::Get
        && exact("Host", &format!("127.0.0.1:{port}"))
        && exact("Sec-Fetch-Mode", "navigate")
        && exact("Sec-Fetch-Dest", "document")
        && exact("Sec-Fetch-Site", site)
        && !request
            .headers()
            .iter()
            .any(|h| h.field.equiv("Purpose") || h.field.equiv("Sec-Purpose"))
}

enum Action {
    Show(Duration),
    Continue(Ticket),
    Deny,
}
fn take_action(
    slot: &mut Option<Ticket>,
    request: &Request,
    port: u16,
    login: &str,
    generation: u64,
) -> Action {
    let Some(ticket) = slot.as_mut() else {
        return Action::Deny;
    };
    if !ticket.valid(login, generation) {
        return Action::Deny;
    }
    if !ticket.opened && request.url() == ticket.path && document(request, port, "none") {
        ticket.opened = true;
        return Action::Show(TIMEOUT.saturating_sub(ticket.created.elapsed()));
    }
    if ticket.opened
        && request.url() == format!("{}continue", ticket.path)
        && document(request, port, "same-origin")
    {
        if let Some(ticket) = slot.take() {
            return Action::Continue(ticket);
        }
    }
    Action::Deny
}

#[cfg(windows)]
fn destination(ticket: Ticket) -> Result<Url, String> {
    let (choice, auth_url) = super::saved_browser_choice(&ticket.login)?;
    let choice = choice.ok_or("CODEX_PRIVATE_BROWSER_SESSION_INVALID")?;
    let link = super::checked_browser_link(&auth_url, Some(&choice))?;
    // The grant starts here, after the foreground tab is ready. Its digest
    // still covers the original hinted URL, never the local ticket address.
    crate::modules::edge_host::arm(
        &ticket.login,
        &choice,
        &link,
        ticket.private,
        ticket.surface,
    )?;
    Ok(link)
}

#[cfg(windows)]
pub(super) fn respond(request: Request, port: u16, login: &str) {
    let action = PENDING
        .lock()
        .map(|mut slot| {
            take_action(
                &mut slot,
                &request,
                port,
                login,
                LOGIN_SURFACE.load(Ordering::Acquire),
            )
        })
        .unwrap_or(Action::Deny);
    send(request, action, |ticket| {
        destination(ticket).ok().map(|url| url.to_string())
    });
}

fn send(request: Request, action: Action, resolve: impl FnOnce(Ticket) -> Option<String>) {
    let page;
    let (status, body, next) = match action {
        Action::Show(remaining) => {
            // Leave a small margin for rendering and the loopback navigation.
            let millis = remaining.as_millis().saturating_sub(1000);
            page = PAGE.replace("__REMAINING_MS__", &millis.to_string());
            (200, page.as_str(), None)
        }
        Action::Continue(ticket) => {
            match resolve(ticket).and_then(|s| Header::from_bytes("Location", s).ok()) {
                Some(header) => (303, "", Some(header)),
                None => (410, EXPIRED, None),
            }
        }
        Action::Deny => (410, EXPIRED, None),
    };
    let mut response = Response::from_string(body).with_status_code(status);
    for (name, value) in [
        ("Content-Type", "text/html; charset=utf-8"),
        ("Cache-Control", "no-store"), ("Referrer-Policy", "no-referrer"),
        ("X-Content-Type-Options", "nosniff"),
        ("Content-Security-Policy", "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'"),
    ] {
        response.add_header(Header::from_bytes(name, value).unwrap());
    }
    if let Some(header) = next {
        response.add_header(header);
    }
    let _ = request.respond(response);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::{TcpListener, TcpStream},
    };

    #[test]
    fn edge_launch_is_one_use_and_bound_to_the_foreground_login() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tiny_http::Server::from_listener(listener, None).unwrap();
        let port = addr.port();
        let host = addr.to_string();
        let mut slot = Some(Ticket::new("test-a", 5, true));
        let start = slot.as_ref().unwrap().path.clone();
        let next = format!("{start}continue");
        let mut visits = 0;
        let host = host.as_str();
        let start = start.as_str();
        let next = next.as_str();
        let extra = format!("{start}?x");
        #[rustfmt::skip]
        let cases = [
            ("GET", host, "same-origin", "document", next, "test-a", 5, 410),
            ("POST", host, "none", "document", start, "test-a", 5, 410),
            ("GET", "example.invalid", "none", "document", start, "test-a", 5, 410),
            ("GET", host, "cross-site", "document", start, "test-a", 5, 410),
            ("GET", host, "none", "iframe", start, "test-a", 5, 410),
            ("GET", host, "none", "document", extra.as_str(), "test-a", 5, 410),
            ("GET", host, "none", "document", start, "test-b", 5, 410),
            ("GET", host, "none", "document", start, "test-a", 6, 410),
            ("GET", host, "none", "document", start, "test-a", 5, 200),
            ("GET", host, "none", "document", start, "test-a", 5, 410),
            ("GET", host, "none", "document", next, "test-a", 5, 410),
            ("GET", host, "same-origin", "document", next, "test-b", 5, 410),
            ("GET", host, "same-origin", "document", next, "test-a", 6, 410),
            ("GET", host, "same-origin", "document", next, "test-a", 5, 303),
            ("GET", host, "same-origin", "document", next, "test-a", 5, 410),
        ];
        for (method, host, site, dest, path, login, generation, expected) in cases {
            let timeout = Duration::from_secs(5);
            let mut socket = TcpStream::connect_timeout(&addr, timeout).unwrap();
            socket.set_read_timeout(Some(timeout)).unwrap();
            write!(socket,"{method} {path} HTTP/1.1\r\nHost: {host}\r\nSec-Fetch-Site: {site}\r\nSec-Fetch-Mode: navigate\r\nSec-Fetch-Dest: {dest}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").unwrap();
            let req = server.recv_timeout(timeout).unwrap().unwrap();
            if expected == 303 {
                // A first-run browser prompt can hold focus well past 25s.
                slot.as_mut().unwrap().created -= Duration::from_secs(90);
            }
            let action = take_action(&mut slot, &req, port, login, generation);
            send(req, action, |ticket| {
                assert!(ticket.private && ticket.valid("test-a", 5));
                visits += 1;
                Some("https://example.invalid/selected".into())
            });
            let mut res = String::new();
            socket.read_to_string(&mut res).unwrap();
            assert!(res.starts_with(&format!("HTTP/1.1 {expected} ")));
            assert!(res.to_lowercase().contains("cache-control: no-store"));
            assert!(res.to_lowercase().contains("referrer-policy: no-referrer"));
            assert_eq!(
                res.contains("https://example.invalid/selected"),
                expected == 303
            );
            assert_eq!(res.contains("document.hasFocus()"), expected == 200);
            assert!(!res.contains("__REMAINING_MS__"));
            assert!(!res.contains("test-a") && !res.contains(start));
        }
        assert_eq!(visits, 1);
        assert!(slot.is_none());
        assert_eq!(TIMEOUT, Duration::from_secs(180));
        let mut expired = Ticket::new("test-a", 5, false);
        expired.created -= TIMEOUT;
        assert!(!expired.valid("test-a", 5));
        assert_ne!(expired.path, start);
    }
}
