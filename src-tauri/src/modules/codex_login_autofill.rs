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
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{menu::MenuItem, WebviewWindow, Wry};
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

// A menu choice is bound to an already observed step in one document.
// Never queue a generic "fill the next field" command across a navigation.
const CLICK_LIMIT: Duration = Duration::from_millis(1500);

#[derive(PartialEq)]
struct Offer {
    page: Url,
    generation: u64,
    document: String,
    field: Field,
    has_email: bool,
}

impl Offer {
    fn authorized(&self, request: Option<(Self, Instant)>, now: Instant) -> Option<Instant> {
        let (original, clicked) = request?;
        (original == *self && now.duration_since(clicked) < CLICK_LIMIT).then_some(clicked)
    }
}

#[derive(Default)]
struct ClickSlot {
    offered: Option<Offer>,
    clicked: Option<Instant>,
}

impl ClickSlot {
    fn show(&mut self, offer: Option<Offer>) -> bool {
        if self.offered == offer {
            return false;
        }
        self.offered = offer;
        self.clicked = None;
        true
    }

    fn click(&mut self, page: &Url, generation: u64, now: Instant) {
        if self.clicked.is_none()
            && self
                .offered
                .as_ref()
                .is_some_and(|offer| offer.page == *page && offer.generation == generation)
        {
            self.clicked = Some(now);
        }
    }

    // Consume before inspecting again, so even a failed read spends the click.
    fn take(&mut self) -> Option<(Offer, Instant)> {
        let clicked = self.clicked.take()?;
        Some((self.offered.take()?, clicked))
    }
}

struct Button {
    item: MenuItem<Wry>,
    labels: [&'static str; 4],
}

impl Button {
    fn display(&self, field: Option<Field>) {
        let index = match field {
            None => 0,
            Some(Field::Email) => 1,
            Some(Field::Password) => 2,
            Some(Field::Code) => 3,
        };
        let _ = self.item.set_enabled(false);
        if self.item.set_text(self.labels[index]).is_ok() && field.is_some() {
            let _ = self.item.set_enabled(true);
        }
    }
}

pub(super) struct FillControl(Arc<Run>);

impl FillControl {
    // Only the native menu handler can create this single-use request.
    pub(super) fn click(&self, window: &WebviewWindow) {
        let run = &self.0;
        if !run.current()
            || super::foreground() != run.handle
            || !window
                .hwnd()
                .is_ok_and(|handle| handle.0 as usize == run.handle)
        {
            return;
        }
        let Ok(page) = window.url() else { return };
        if let Ok(mut slot) = run.slot.lock() {
            slot.click(
                &page,
                run.navigation.load(Ordering::Acquire),
                Instant::now(),
            );
        }
    }
}

struct Run {
    selection: Selection,
    handle: usize,
    started: Instant,
    stopped: AtomicBool,
    on_auth: AtomicBool,
    navigation: AtomicU64,
    slot: Mutex<ClickSlot>,
}

impl Run {
    // Do not call the UI dispatcher with the shared slot locked.
    fn show(&self, button: &Button, offer: Option<Offer>) {
        let field = offer.as_ref().map(|offer| offer.field);
        let changed = self.slot.lock().is_ok_and(|mut slot| slot.show(offer));
        if changed {
            button.display(field);
        }
    }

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
        clicked: Option<Instant>,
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
                        || clicked.is_some_and(|time| time.elapsed() >= CLICK_LIMIT)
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

    async fn follow(self: &Arc<Self>, window: WebviewWindow, button: &Button) {
        let mut previous = None;
        let mut rejected = 0;
        let inspect = format!(
            "(() => {{const f = ({FIELDS})(); const target = f.inspect(); \
             return target && {{...target, documentId: String(performance.timeOrigin)}};}})()"
        );
        loop {
            sleep(Duration::from_millis(250)).await;
            let request = self.slot.lock().ok().and_then(|mut slot| slot.take());
            if request.is_some() {
                button.display(None);
            }
            match self.session_matches() {
                Some(false) => return,
                None => {
                    self.show(button, None);
                    continue;
                }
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
            if !eligible_page(&page) || super::foreground() != self.handle {
                self.show(button, None);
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
                    None,
                )
                .await
            else {
                self.show(button, None);
                continue;
            };
            let Ok(target) = serde_json::from_str::<Target>(&reply) else {
                self.show(button, None);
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
                Ok(None) => {
                    self.show(button, None);
                    continue;
                }
                Err(_) => return,
            };
            let at = now_timestamp();
            if !self.current()
                || generation != self.navigation.load(Ordering::Acquire)
                || super::foreground() != self.handle
                || (field == Field::Code && !fresh_code(at, at))
            {
                self.show(button, None);
                continue;
            }
            let offer = Offer {
                page: page.clone(),
                generation,
                document: target.document_id.clone(),
                field,
                has_email: target.email.is_some(),
            };
            let Some(clicked) = offer.authorized(request, Instant::now()) else {
                self.show(button, Some(offer));
                continue;
            };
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
                .evaluate(&window, page, generation, script, code_time, Some(clicked))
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

pub(super) fn start(
    window: &WebviewWindow,
    selection: Selection,
    item: MenuItem<Wry>,
    labels: [&'static str; 4],
) -> Option<FillControl> {
    let handle = window.hwnd().ok()?;
    let button = Button { item, labels };
    let run = Arc::new(Run {
        selection,
        handle: handle.0 as usize,
        started: Instant::now(),
        stopped: AtomicBool::new(false),
        on_auth: AtomicBool::new(false),
        navigation: AtomicU64::new(0),
        slot: Mutex::default(),
    });
    if window.label() != OAUTH_WINDOW_LABEL || !run.current() {
        return None;
    }
    let control = FillControl(run.clone());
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
                    tauri::async_runtime::spawn(async move {
                        run.follow(live, &button).await;
                        run.show(&button, None);
                    });
                }
            }
        })
        .ok()?;
    Some(control)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer() -> Offer {
        Offer {
            page: Url::parse("https://example.invalid/log-in").unwrap(),
            generation: 7,
            document: "one".into(),
            field: Field::Email,
            has_email: false,
        }
    }

    #[test]
    fn each_field_requires_a_fresh_explicit_menu_click() {
        let now = Instant::now();
        let mut slot = ClickSlot::default();
        slot.click(&offer().page, 7, now);
        slot.show(Some(offer()));
        assert!(offer().authorized(slot.take(), now).is_none());
        slot.click(&offer().page, 7, now);
        slot.click(&offer().page, 7, now);
        assert_eq!(offer().authorized(slot.take(), now), Some(now));
        assert!(offer().authorized(slot.take(), now).is_none());
        slot.show(Some(offer()));
        slot.click(&offer().page, 7, now);
        assert!(offer().authorized(slot.take(), now + CLICK_LIMIT).is_none());
    }

    #[test]
    fn navigation_identity_and_step_changes_cancel_a_click() {
        let now = Instant::now();
        let mut slot = ClickSlot::default();
        slot.show(Some(offer()));
        let next_page = offer().page.join("/password").unwrap();
        slot.click(&next_page, 7, now);
        slot.click(&offer().page, 8, now);
        assert!(slot.take().is_none());
        for changed in [
            Offer {
                page: next_page,
                ..offer()
            },
            Offer {
                generation: 8,
                ..offer()
            },
            Offer {
                document: "two".into(),
                ..offer()
            },
            Offer {
                field: Field::Password,
                ..offer()
            },
            Offer {
                has_email: true,
                ..offer()
            },
        ] {
            slot.show(Some(offer()));
            slot.click(&offer().page, 7, now);
            assert!(changed.authorized(slot.take(), now).is_none());
        }
        slot.show(Some(offer()));
        slot.click(&offer().page, 7, now);
        slot.show(None);
        assert!(slot.take().is_none());
    }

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
