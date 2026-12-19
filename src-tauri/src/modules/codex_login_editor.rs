//! WebView2's own editor menu. The user right-clicks a specific field and
//! chooses one Paste action. No DOM access, field discovery or navigation.
use super::{active, discard_previous, fields, raw, Field, Problem, Selection, OAUTH_WINDOW_LABEL};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use tauri::{Manager, WebviewWindow};
use url::Url;
use webview2_com::{
    take_pwstr, ContextMenuRequestedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2ContextMenuRequestedEventArgs as Request, ICoreWebView2Deferral,
        ICoreWebView2_11,
    },
    NavigationStartingEventHandler,
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{HWND, POINT},
        UI::WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, KillTimer, SetTimer,
            TrackPopupMenu, HMENU, MF_SEPARATOR, MF_STRING, TPM_NONOTIFY, TPM_RETURNCMD,
            TPM_RIGHTBUTTON,
        },
    },
};
use windows_core::{Interface, BOOL, PWSTR};

// COM objects stay on the WebView's owning thread. A single turn of the UI
// loop is necessary before opening a native popup (no reentrant WebView calls).
type Pending = (usize, Box<dyn FnOnce()>);
thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

unsafe extern "system" fn show_deferred(_: HWND, _: u32, id: usize, _: u32) {
    // SAFETY: this thread created the timer with no HWND.
    let _ = unsafe { KillTimer(None, id) };
    let task = PENDING.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().is_some_and(|(token, _)| *token == id) {
            slot.take()
        } else {
            None
        }
    });
    if let Some((_, show)) = task {
        show();
    }
}

struct Complete(ICoreWebView2Deferral);
impl Drop for Complete {
    fn drop(&mut self) {
        // SAFETY: the deferral is owned and completed exactly once on this STA.
        let _ = unsafe { self.0.Complete() };
    }
}

struct Popup(HMENU);
impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: this is our private, unattached popup.
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

fn choose(owner: HWND, labels: [&str; 4]) -> Option<i32> {
    // SAFETY: all menu strings remain valid through AppendMenuW, which copies
    // them. No window messages are sent for a selection, only the return value.
    unsafe {
        let popup = Popup(CreatePopupMenu().ok()?);
        for (i, label) in labels.into_iter().enumerate() {
            if i == 3 {
                AppendMenuW(popup.0, MF_SEPARATOR, 0, PCWSTR::null()).ok()?;
            }
            let wide: Vec<u16> = label.encode_utf16().chain([0]).collect();
            AppendMenuW(popup.0, MF_STRING, i + 1, PCWSTR(wide.as_ptr())).ok()?;
        }
        let mut point = POINT::default();
        GetCursorPos(&mut point).ok()?;
        Some(
            TrackPopupMenu(
                popup.0,
                TPM_NONOTIFY | TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                owner,
                None,
            )
            .0,
        )
    }
}

// Resolve the browser's current native Paste command. Never synthesize one
// or override an unavailable or disabled editing action.
fn editable_request(args: &Request) -> Option<(Url, i32)> {
    // SAFETY: all calls are synchronous in WebView2's menu event on its STA.
    unsafe {
        let target = args.ContextMenuTarget().ok()?;
        let (mut main, mut editable) = (BOOL::default(), BOOL::default());
        target.IsRequestedForMainFrame(&mut main).ok()?;
        target.IsEditable(&mut editable).ok()?;
        let mut uri = PWSTR::null();
        target.PageUri(&mut uri).ok()?;
        let page = Url::parse(&take_pwstr(uri)).ok()?;
        if !fields::same_editor(&page, &page, main.as_bool(), editable.as_bool(), 0, 0) {
            return None;
        }
        let items = args.MenuItems().ok()?;
        let mut count = 0;
        items.Count(&mut count).ok()?;
        for i in 0..count {
            let item = items.GetValueAtIndex(i).ok()?;
            let mut name = PWSTR::null();
            item.Name(&mut name).ok()?;
            if take_pwstr(name) == "paste" {
                let mut enabled = BOOL::default();
                item.IsEnabled(&mut enabled).ok()?;
                let mut command = -1;
                item.CommandId(&mut command).ok()?;
                return (enabled.as_bool() && command > 0).then_some((page, command));
            }
        }
        None
    }
}

pub(super) fn install(
    window: &WebviewWindow,
    selection: Selection,
    labels: [&'static str; 4],
    feedback: impl Fn(Result<Option<u64>, Problem>) + Clone + Send + 'static,
) {
    let app = window.app_handle().clone();
    let Ok(handle) = window.hwnd() else { return };
    let expected = handle.0 as usize;
    let _ = window.with_webview(move |webview| {
        // SAFETY: Wry supplies the controller on the owning thread. Neither
        // the controller nor any of the callbacks' COM values leave that thread.
        unsafe {
            let Ok(core) = webview.controller().CoreWebView2() else {
                return;
            };
            let Ok(browser) = core.cast::<ICoreWebView2_11>() else {
                return;
            };
            let document = Rc::new(Cell::new(0u64));
            let generation = document.clone();
            let mut token = 0;
            let navigation = NavigationStartingEventHandler::create(Box::new(move |_, _| {
                generation.set(generation.get().wrapping_add(1));
                Ok(())
            }));
            if browser
                .add_NavigationStarting(&navigation, &mut token)
                .is_err()
            {
                return;
            }
            let handler = ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let Some((page, command)) = editable_request(&args) else {
                    return Ok(());
                };
                if PENDING.with(|slot| slot.borrow().is_some()) {
                    return Ok(());
                }
                let Some(live) = app.get_webview_window(OAUTH_WINDOW_LABEL) else {
                    return Ok(());
                };
                let Ok(owner) = live.hwnd() else {
                    return Ok(());
                };
                if owner.0 as usize != expected || !active(&live, &selection.login) {
                    return Ok(());
                }
                let complete = Complete(args.GetDeferral()?);
                let id = SetTimer(None, 0, 10, Some(show_deferred));
                if id == 0 {
                    return Ok(());
                }
                let opened = document.get();
                let document = document.clone();
                let selection = selection.clone();
                let feedback = feedback.clone();
                let show = move || {
                    let _complete = complete;
                    let current = || {
                        live.hwnd().is_ok_and(|h| h.0 as usize == expected)
                            && active(&live, &selection.login)
                            && live.url().is_ok_and(|url| {
                                fields::same_editor(&page, &url, true, true, opened, document.get())
                            })
                    };
                    if !current() || args.SetHandled(true).is_err() {
                        return;
                    }
                    let field = match choose(HWND(owner.0), labels) {
                        Some(1) => Field::Email,
                        Some(2) => Field::Password,
                        Some(3) => Field::Code,
                        Some(0) => return,
                        _ => {
                            if current() {
                                let _ = args.SetHandled(false);
                            }
                            return;
                        }
                    };
                    let result = (|| {
                        if !current() {
                            return Err(Problem::Inactive);
                        }
                        let (_, sequence) = selection.copy(&live, field)?;
                        if !current() || raw::seq_num() != Some(sequence) {
                            return Err(Problem::Inactive);
                        }
                        args.SetSelectedCommandId(command)
                            .map_err(|_| Problem::Clipboard)?;
                        Ok(None)
                    })();
                    if result.is_err() {
                        discard_previous(&selection.last);
                    }
                    drop(_complete);
                    feedback(result);
                };
                PENDING.with(|slot| *slot.borrow_mut() = Some((id, Box::new(show))));
                Ok(())
            }));
            let _ = browser.add_ContextMenuRequested(&handler, &mut token);
        }
    });
}
