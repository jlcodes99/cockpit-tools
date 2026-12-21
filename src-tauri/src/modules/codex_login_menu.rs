//! Native sign-in controls scoped to a single Cockpit WebView and OAuth choice.
use super::{now_timestamp, OAUTH_STATE, OAUTH_WINDOW_LABEL};
use crate::modules::codex_account;
use clipboard_win::{options::NoClear, raw, Clipboard};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::{Manager, WebviewWindow};
use zeroize::Zeroizing;

#[path = "codex_login_autofill.rs"]
mod autofill;
#[path = "codex_login_editor.rs"]
mod editor;
#[path = "codex_login_fields.rs"]
mod fields;
use fields::{copy_value, eligible_page, Field, Problem};

fn foreground() -> usize {
    // SAFETY: the handle is compared only, never dereferenced or retained by Windows.
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as usize }
}

pub(super) fn active_opener(app: &tauri::AppHandle) -> Option<usize> {
    let main = app.get_webview_window("main")?.hwnd().ok()?.0 as usize;
    (main != 0 && foreground() == main).then_some(main)
}

fn may_focus(opener: usize, login: usize, active: usize, current: bool) -> bool {
    opener != 0 && login != 0 && opener != login
        && (active == opener || active == login)
        && current
}

// One handoff for an explicit click in the foreground main window. Never
// promote the login later if the user has moved on to another application.
pub(super) fn focus_opened_window(window: &WebviewWindow, opener: usize, surface: u64) {
    let login = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Ok(handle) = login.hwnd() else { return };
        let handle = handle.0 as usize;
        let active = foreground();
        let current = || surface == super::LOGIN_SURFACE.load(Ordering::Acquire);
        if !may_focus(opener, handle, active, current()) {
            return;
        }
        if active == opener && login.set_focus().is_err() {
            return;
        }
        if foreground() == handle && current() {
            let _ = login.as_ref().set_focus();
        }
    });
}

#[test]
fn sign_in_focus_stays_with_the_current_window_and_selection() {
    assert!(may_focus(10, 20, 10, true));
    assert!(may_focus(10, 20, 20, true));
    for active in [0, 30] {
        assert!(!may_focus(10, 20, active, true));
    }
    assert!(!may_focus(10, 20, 10, false));
    assert!(!may_focus(0, 20, 20, true));
    assert!(!may_focus(10, 0, 10, true));
    assert!(!may_focus(10, 10, 10, true));
}

// WebView2's child control can own keyboard focus while the Tauri
// parent reports is_focused() == false. Require the top-level foreground
// HWND even during native menu dispatch.
fn foreground_login(handle: usize, active: usize, surface: u64, current: u64) -> bool {
    handle != 0 && handle == active && surface == current
}

#[test]
fn menu_requires_the_selected_foreground_window_even_with_child_focus() {
    assert!(foreground_login(20, 20, 4, 4));
    assert!(!foreground_login(20, 30, 4, 4));
    assert!(!foreground_login(20, 20, 4, 5));
    assert!(!foreground_login(0, 0, 4, 4));
}

/// The remote page never receives a command for requesting account data.
fn active(window: &WebviewWindow, selection: &Selection) -> bool {
    if window.label() != OAUTH_WINDOW_LABEL
        || !window.hwnd().is_ok_and(|handle| {
            foreground_login(
                handle.0 as usize,
                foreground(),
                selection.surface,
                super::LOGIN_SURFACE.load(Ordering::Acquire),
            )
        })
        || !window.url().is_ok_and(|url| eligible_page(&url))
    {
        return false;
    }
    OAUTH_STATE.lock().is_ok_and(|state| {
        state.as_ref().is_some_and(|pending| {
            pending.login_id == selection.login
                && pending.saved_login.as_ref().is_none_or(|choice| {
                    choice.id == selection.id && choice.email.eq_ignore_ascii_case(&selection.email)
                })
                && pending.expires_at > now_timestamp()
                && pending.code.is_none()
                && pending.device_auth_id.is_none()
        })
    })
}

// Windows understands this registered format as an opt-out of clipboard
// history and cloud sync. Set it before writing the text, under the same lock.
fn write_private(window: &WebviewWindow, text: &str) -> Result<NonZeroU32, Problem> {
    let name = raw::register_format("ExcludeClipboardContentFromMonitorProcessing")
        .ok_or(Problem::Clipboard)?;
    let hwnd = window.hwnd().map_err(|_| Problem::Clipboard)?;
    let _guard = Clipboard::new_attempts_for(hwnd.0, 8).map_err(|_| Problem::Clipboard)?;
    raw::empty().map_err(|_| Problem::Clipboard)?;
    raw::set_without_clear(name.get(), &1u32.to_le_bytes()).map_err(|_| Problem::Clipboard)?;
    raw::set_string_with(text, NoClear).map_err(|_| Problem::Clipboard)?;
    raw::seq_num().ok_or_else(|| {
        let _ = raw::empty();
        Problem::Clipboard
    })
}

type LastCopy = Arc<Mutex<Option<NonZeroU32>>>;

fn clear_own_copy(last: &LastCopy, expected: NonZeroU32) -> bool {
    let Ok(mut current) = last.lock() else {
        return true;
    };
    if *current != Some(expected) {
        return true;
    }
    let Ok(_guard) = Clipboard::new_attempts(3) else {
        return false;
    };
    fields::retire_copy(&mut current, expected, raw::seq_num(), || {
        raw::empty().is_ok()
    })
}

fn schedule_clear(last: LastCopy, expected: NonZeroU32, duration: Duration) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(duration).await;
        for _ in 0..12 {
            if clear_own_copy(&last, expected) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    });
}

fn discard_previous(last: &LastCopy) {
    let sequence = last.lock().ok().and_then(|slot| *slot);
    if let Some(expected) = sequence {
        if !clear_own_copy(last, expected) {
            schedule_clear(last.clone(), expected, Duration::ZERO);
        }
    }
}

#[derive(Clone)]
struct Selection {
    login: String,
    id: String,
    email: String,
    surface: u64,
    last: LastCopy,
}

impl Selection {
    fn value(
        id: &str,
        email: &str,
        field: Field,
        now: i64,
    ) -> Result<(Zeroizing<String>, u64), Problem> {
        let mut account = codex_account::load_account_checked(id)
            .map_err(|_| Problem::Missing)?
            .ok_or(Problem::Missing)?;
        let password = Zeroizing::new(account.account_password.take().unwrap_or_default());
        let secret = Zeroizing::new(account.two_factor_secret.take().unwrap_or_default());
        if account.id != id
            || !account.email.eq_ignore_ascii_case(email)
            || account.is_api_key_auth()
            || account.is_web_session_auth()
            || account.is_agent_identity_auth()
            || codex_account::is_chatgpt_plan_account(&account)
            || codex_account::is_grok_upstream_provider(&account)
        {
            return Err(Problem::Inactive);
        }
        copy_value(field, &account.email, &password, &secret, now)
    }

    fn copy(&self, window: &WebviewWindow, field: Field) -> Result<(u64, NonZeroU32), Problem> {
        if !active(window, self) {
            return Err(Problem::Inactive);
        }
        let (text, seconds) = Self::value(&self.id, &self.email, field, now_timestamp())?;
        if !active(window, self) {
            return Err(Problem::Inactive);
        }
        let mut last = self.last.lock().map_err(|_| Problem::Clipboard)?;
        let sequence = write_private(window, &text)?;
        *last = Some(sequence);
        drop(last);
        schedule_clear(self.last.clone(), sequence, Duration::from_secs(seconds));
        Ok((seconds, sequence))
    }
}

/// The caller must have checked the active OAuth selection and document.
/// A field request can never expose the stored authenticator seed.
pub(crate) fn selected_field(
    choice: &super::SavedLogin,
    step: &str,
) -> Result<Zeroizing<String>, &'static str> {
    let field = match step {
        "email" => Field::Email,
        "password" => Field::Password,
        "totp" => Field::Code,
        _ => return Err("unavailable"),
    };
    Selection::value(&choice.id, &choice.email, field, now_timestamp())
        .map(|(value, _)| value)
        .map_err(|problem| match problem {
            Problem::Rollover => "rollover",
            _ => "unavailable",
        })
}

pub(super) fn install(
    window: &WebviewWindow,
    login: String,
    id: String,
    email: String,
    surface: u64,
) -> tauri::Result<()> {
    let last = LastCopy::default();
    let selection = Selection {
        login,
        id,
        email,
        surface,
        last: last.clone(),
    };
    let language = crate::modules::config::get_user_config()
        .language
        .to_ascii_lowercase();
    let zh = language.starts_with("zh");
    let traditional = language.contains("tw") || language.contains("hant");
    let tr = move |cn: &'static str, tw: &'static str, en: &'static str| {
        if traditional {
            tw
        } else if zh {
            cn
        } else {
            en
        }
    };
    let item = |label: &str, enabled| MenuItem::new(window, label, enabled, None::<&str>);
    // Only an explicit saved-login choice offers click-to-fill. Legacy
    // reauthorization keeps its original copy and context menu commands.
    let steps = [
        tr("填入当前项", "填入目前欄位", "Fill current field"),
        tr("填入邮箱", "填入信箱", "Fill email"),
        tr("填入密码", "填入密碼", "Fill password"),
        tr("填入动态码", "填入驗證碼", "Fill code"),
    ];
    let fill = item(steps[0], false)?;
    let control = autofill::start(window, selection.clone(), fill.clone(), steps);
    let address = item(tr("复制邮箱", "複製信箱", "Copy email"), true)?;
    let password = item(tr("复制密码", "複製密碼", "Copy password"), true)?;
    let code = item(tr("复制动态码", "複製驗證碼", "Copy code"), true)?;
    let ready = if control.is_some() {
        tr(
            "每步点左侧填入，核对后继续",
            "每步按左側填入，確認後繼續",
            "Click Fill for each step, then review and continue.",
        )
    } else {
        tr(
            "右键输入框或复制后按 Ctrl+V",
            "右鍵點選欄位或複製後按 Ctrl+V",
            "Right-click a field or copy and press Ctrl+V",
        )
    };
    let status = item(ready, false)?;
    let menu = if control.is_some() {
        Menu::with_items(window, &[&fill, &address, &password, &code, &status])?
    } else {
        Menu::with_items(window, &[&address, &password, &code, &status])?
    };
    window.set_menu(menu)?;
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            discard_previous(&last);
        }
    });
    let revision = Arc::new(AtomicU64::new(0));
    let feedback = move |result: Result<Option<u64>, Problem>| {
        let message = match result {
            Ok(None) => tr(
                "请核对当前输入框",
                "請確認目前欄位",
                "Check the selected field",
            )
            .into(),
            Ok(Some(seconds)) => format!(
                "{} · {}s",
                tr(
                    "已复制，按 Ctrl+V",
                    "已複製，按 Ctrl+V",
                    "Copied, press Ctrl+V"
                ),
                seconds
            ),
            Err(Problem::Rollover) => tr(
                "动态码即将刷新，请稍后再点",
                "驗證碼即將更新，請稍後再按",
                "Code expiring, retry in a moment",
            )
            .into(),
            Err(Problem::Missing) => tr(
                "请检查此账号的保存信息",
                "請檢查此帳號的儲存資訊",
                "Check saved details for this account",
            )
            .into(),
            Err(Problem::Inactive) => tr(
                "请重新打开登录页",
                "請重新開啟登入頁",
                "Reopen sign-in from Cockpit",
            )
            .into(),
            Err(Problem::Clipboard) => tr(
                "复制失败，请重试",
                "複製失敗，請重試",
                "Copy failed, try again",
            )
            .into(),
        };
        let stamp = revision.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = status.set_text(message);
        // Clear the acknowledgement without erasing feedback from a newer click.
        let latest = revision.clone();
        let feedback = status.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            if latest.load(Ordering::Relaxed) == stamp {
                let _ = feedback.set_text(ready);
            }
        });
    };
    let labels = [
        tr(
            "粘贴所选账号的邮箱",
            "貼上所選帳號的信箱",
            "Paste selected email",
        ),
        tr(
            "粘贴所选账号的密码",
            "貼上所選帳號的密碼",
            "Paste selected password",
        ),
        tr(
            "粘贴所选账号的动态码",
            "貼上所選帳號的驗證碼",
            "Paste selected code",
        ),
        tr("其他编辑选项…", "其他編輯選項…", "More editing options…"),
    ];
    editor::install(window, selection.clone(), labels, feedback.clone());
    window.on_menu_event(move |owner, event| {
        if event.id() == fill.id() {
            if let (Some(control), Some(live)) =
                (&control, owner.get_webview_window(OAUTH_WINDOW_LABEL))
            {
                control.click(&live);
            }
            return;
        }
        let field = if event.id() == address.id() {
            Field::Email
        } else if event.id() == password.id() {
            Field::Password
        } else if event.id() == code.id() {
            Field::Code
        } else {
            return;
        };
        let Some(live) = owner.get_webview_window(OAUTH_WINDOW_LABEL) else {
            return;
        };
        let result = selection.copy(&live, field);
        if result.is_err() {
            discard_previous(&selection.last);
        }
        feedback(result.map(|(seconds, _)| Some(seconds)));
    });
    Ok(())
}
