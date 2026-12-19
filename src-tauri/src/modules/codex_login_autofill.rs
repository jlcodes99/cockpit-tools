//! One foreground sign-in in the WebView that Cockpit opened for the selected
//! account. No IPC is exposed to the website, and the page owns submission.
use super::super::LOGIN_SURFACE;
use super::{
    eligible_page,
    fields::{fresh_code, next_field},
    now_timestamp, Field, Problem, Selection, OAUTH_STATE, OAUTH_WINDOW_LABEL,
};
use serde::Deserialize;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tauri::WebviewWindow;
use tokio::{
    sync::oneshot,
    time::{sleep, timeout},
};
use url::Url;
use webview2_com::{take_pwstr, ExecuteScriptCompletedHandler, NavigationStartingEventHandler};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows_core::{PCWSTR, PWSTR};
use zeroize::Zeroizing;

const FIELDS: &str = include_str!("../../../extensions/edge/login-fields.js");
const LIMIT: Duration = Duration::from_secs(120);

// Only a rejection before dispatch is unconditionally safe to retry. A
// missing reply after ExecuteScript may mean the page has already advanced.
#[derive(Debug, PartialEq)]
enum Evaluation {
    Deferred,
    Completed(String),
}

#[derive(Debug, PartialEq)]
enum WriteAction {
    Wait,
    Advance,
    Recheck,
    Stop,
}

fn write_action(reply: Option<Evaluation>, rejected: u8, crossed_period: bool) -> WriteAction {
    match reply {
        Some(Evaluation::Deferred) => WriteAction::Wait,
        Some(Evaluation::Completed(result)) if result == "true" => WriteAction::Advance,
        Some(Evaluation::Completed(result)) if result == "false" => {
            if crossed_period {
                WriteAction::Wait
            } else if rejected < 2 {
                WriteAction::Recheck
            } else {
                WriteAction::Stop
            }
        }
        _ => WriteAction::Stop,
    }
}

struct Run {
    selection: Selection,
    handle: usize,
    started: Instant,
    stopped: AtomicBool,
    on_auth: AtomicBool,
    navigation: AtomicU64,
}

impl Run {
    fn live(&self) -> bool {
        !self.stopped.load(Ordering::Acquire)
            && self.selection.surface == LOGIN_SURFACE.load(Ordering::Acquire)
            && self.started.elapsed() < LIMIT
    }

    fn current(&self) -> bool {
        self.session_matches() == Some(true)
    }

    // None means the state is temporarily busy. Never authorize a script on
    // that result, but let the polling loop check again after the lock clears.
    fn session_matches(&self) -> Option<bool> {
        if !self.live() {
            return Some(false);
        }
        let state = match OAUTH_STATE.try_lock() {
            Ok(state) => state,
            Err(std::sync::TryLockError::WouldBlock) => return None,
            Err(std::sync::TryLockError::Poisoned(_)) => return Some(false),
        };
        Some(state.as_ref().is_some_and(|pending| {
            pending.login_id == self.selection.login
                && pending.expires_at > now_timestamp()
                && pending.code.is_none()
                && pending.device_auth_id.is_none()
                && pending.saved_login.as_ref().is_some_and(|choice| {
                    choice.id == self.selection.id
                        && choice.email.eq_ignore_ascii_case(&self.selection.email)
                })
        }))
    }

    fn observe(&self, url: &Url) -> bool {
        if eligible_page(url) {
            self.on_auth.store(true, Ordering::Release);
            return true;
        }
        // The hosted desktop link redirects to the actual sign-in origin.
        if self.on_auth.load(Ordering::Acquire)
            || !(url.as_str() == "about:blank"
                || (url.scheme() == "https"
                    && url.host_str() == Some("chatgpt.com")
                    && url.port().is_none()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.path() == "/codex/desktop-auth"))
        {
            self.stopped.store(true, Ordering::Release);
        }
        false
    }

    // Wry runs this closure on the WebView's STA. Do not call back into the
    // window dispatcher or take a blocking application lock from this closure.
    async fn evaluate(
        self: &Arc<Self>,
        window: &WebviewWindow,
        page: Url,
        generation: u64,
        script: Zeroizing<String>,
        code_time: Option<i64>,
    ) -> Option<Evaluation> {
        let (send, receive) = oneshot::channel();
        let run = self.clone();
        window
            .with_webview(move |webview| {
                // SAFETY: COM objects remain on their owning thread. ExecuteScript
                // copies the UTF-16 text before returning; no persistent script is added.
                unsafe {
                    let Ok(core) = webview.controller().CoreWebView2() else {
                        return;
                    };
                    let mut source = PWSTR::null();
                    if core.Source(&mut source).is_err() {
                        return;
                    }
                    let Ok(current) = Url::parse(&take_pwstr(source)) else {
                        return;
                    };
                    if current != page
                        || !eligible_page(&current)
                        || generation != run.navigation.load(Ordering::Acquire)
                        || !run.current()
                        || GetForegroundWindow().0 as usize != run.handle
                        || code_time.is_some_and(|at| !fresh_code(at, now_timestamp()))
                        || send.is_closed()
                    {
                        let _ = send.send(Evaluation::Deferred);
                        return;
                    }
                    let wide = Zeroizing::new(script.encode_utf16().chain([0]).collect::<Vec<_>>());
                    let handler =
                        ExecuteScriptCompletedHandler::create(Box::new(move |status, result| {
                            if status.is_ok()
                                && generation == run.navigation.load(Ordering::Acquire)
                            {
                                let _ = send.send(Evaluation::Completed(result));
                            }
                            Ok(())
                        }));
                    let _ = core.ExecuteScript(PCWSTR(wide.as_ptr()), &handler);
                }
            })
            .ok()?;
        timeout(Duration::from_secs(2), receive).await.ok()?.ok()
    }

    async fn follow(self: Arc<Self>, window: WebviewWindow) {
        let mut previous = None;
        let mut rejected = 0;
        let inspect = format!(
            "(() => {{const f = ({FIELDS})(); const target = f.inspect(); \
             return target && {{...target, documentId: String(performance.timeOrigin)}};}})()"
        );
        loop {
            sleep(Duration::from_millis(350)).await;
            match self.session_matches() {
                Some(false) => return,
                None => continue,
                Some(true) => {}
            }
            if !window
                .hwnd()
                .is_ok_and(|hwnd| hwnd.0 as usize == self.handle)
            {
                return;
            }
            let Ok(page) = window.url() else { return };
            // NavigationStarting fires before Source changes. A slow redirect
            // may still report the hosted URL until the first auth page commits.
            // WebView2's child control can hold keyboard focus while Tauri's
            // parent is_focused() is false. evaluate checks the foreground
            // HWND, and the page checks visibility and document.hasFocus().
            if !eligible_page(&page) {
                continue;
            }
            self.on_auth.store(true, Ordering::Release);
            let generation = self.navigation.load(Ordering::Acquire);
            let Some(Evaluation::Completed(reply)) = self
                .evaluate(
                    &window,
                    page.clone(),
                    generation,
                    Zeroizing::new(inspect.clone()),
                    None,
                )
                .await
            else {
                continue;
            };
            let Ok(target) = serde_json::from_str::<Target>(&reply) else {
                continue;
            };
            let selected = &self.selection;
            let field = match next_field(
                previous,
                &target.step,
                target.email.as_deref(),
                &selected.email,
            ) {
                Ok(Some(field)) => field,
                Ok(None) => continue,
                Err(_) => return,
            };
            if !self.current() || generation != self.navigation.load(Ordering::Acquire) {
                continue;
            }
            let at = now_timestamp();
            let value = match Selection::value(&selected.id, &selected.email, field, at) {
                Ok((value, _)) => value,
                Err(Problem::Rollover) => continue,
                Err(_) => return,
            };
            let code_time = (field == Field::Code).then_some(at);
            if code_time.is_some_and(|time| !fresh_code(time, now_timestamp())) {
                continue;
            }
            let Some(script) = target.script(&selected.email, &value, code_time) else {
                return;
            };
            drop(value);
            let reply = self
                .evaluate(&window, page, generation, script, code_time)
                .await;
            let expired = code_time.is_some_and(|at| !fresh_code(at, now_timestamp()));
            match write_action(reply, rejected, expired) {
                WriteAction::Wait => continue,
                WriteAction::Advance if field == Field::Code => return,
                WriteAction::Advance => {
                    previous = Some(field);
                    rejected = 0;
                }
                WriteAction::Recheck => rejected += 1,
                WriteAction::Stop => return,
            }
        }
    }
}

#[derive(Deserialize)]
struct Target {
    step: String,
    email: Option<String>,
    #[serde(rename = "documentId")]
    document_id: String,
}

impl Target {
    fn script(
        &self,
        expected: &str,
        value: &str,
        code_time: Option<i64>,
    ) -> Option<Zeroizing<String>> {
        let step = serde_json::to_string(&self.step).ok()?;
        let expected = serde_json::to_string(expected).ok()?;
        let document = serde_json::to_string(&self.document_id).ok()?;
        let value = Zeroizing::new(serde_json::to_string(value).ok()?);
        let require_email = self.email.is_some();
        let clock = code_time
            .map(|at| format!("Math.floor(Date.now() / 30000) === {} && ", at / 30))
            .unwrap_or_default();
        Some(Zeroizing::new(format!(
            "(() => {{if (window.top !== window || location.origin !== 'https://auth.openai.com' || \
             String(performance.timeOrigin) !== {document}) return false; \
             const f = ({FIELDS})(); return {clock} \
             f.fill({step}, {}, {expected}, {require_email});}})()",
            value.as_str()
        )))
    }
}

pub(super) fn start(window: &WebviewWindow, selection: Selection) -> bool {
    let Ok(handle) = window.hwnd() else {
        return false;
    };
    let run = Arc::new(Run {
        selection,
        handle: handle.0 as usize,
        started: Instant::now(),
        stopped: AtomicBool::new(false),
        on_auth: AtomicBool::new(false),
        navigation: AtomicU64::new(0),
    });
    if window.label() != OAUTH_WINDOW_LABEL || !run.current() {
        return false;
    }
    let lifetime = run.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            lifetime.stopped.store(true, Ordering::Release);
        }
    });
    let live = window.clone();
    window
        .with_webview(move |webview| {
            // SAFETY: register on the controller's owning STA. The callback only
            // retains the run, never the WebView, so closing the window releases it.
            unsafe {
                let Ok(core) = webview.controller().CoreWebView2() else {
                    return;
                };
                let watch = run.clone();
                let navigation =
                    NavigationStartingEventHandler::create(Box::new(move |_, args| {
                        watch.navigation.fetch_add(1, Ordering::AcqRel);
                        let mut uri = PWSTR::null();
                        if let Some(args) = args {
                            if args.Uri(&mut uri).is_ok() {
                                if let Ok(url) = Url::parse(&take_pwstr(uri)) {
                                    watch.observe(&url);
                                    return Ok(());
                                }
                            }
                        }
                        watch.stopped.store(true, Ordering::Release);
                        Ok(())
                    }));
                let mut token = 0;
                if core.add_NavigationStarting(&navigation, &mut token).is_ok() {
                    tauri::async_runtime::spawn(run.follow(live));
                }
            }
        })
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_loss_before_dispatch_can_resume_without_replaying_an_unknown_write() {
        use Evaluation::{Completed, Deferred};
        use WriteAction::*;
        for crossed in [false, true] {
            assert_eq!(write_action(Some(Deferred), 2, crossed), Wait);
            assert_eq!(write_action(None, 0, crossed), Stop);
            assert_eq!(
                write_action(Some(Completed("null".into())), 0, crossed),
                Stop
            );
            assert_eq!(
                write_action(Some(Completed("true".into())), 0, crossed),
                Advance
            );
        }
        assert_eq!(
            write_action(Some(Completed("false".into())), 1, false),
            Recheck
        );
        assert_eq!(
            write_action(Some(Completed("false".into())), 2, false),
            Stop
        );
        assert_eq!(write_action(Some(Completed("false".into())), 2, true), Wait);
    }
}
