use std::sync::Mutex;

use tauri::{Runtime, WebviewWindow};

use crate::modules::config;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowsAppearance {
    pub is_dark: bool,
    pub background_rgb: u32,
}

static LAST_APPEARANCE: Mutex<Option<WindowsAppearance>> = Mutex::new(None);

fn resolve_theme_is_dark(theme: &str, system_is_dark: bool) -> bool {
    match theme.trim().to_ascii_lowercase().as_str() {
        "dark" => true,
        "light" => false,
        _ => system_is_dark,
    }
}

pub fn parse_css_rgb(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed.strip_prefix('#') {
        return match hex.len() {
            6 => u32::from_str_radix(hex, 16).ok(),
            3 => {
                let bytes = hex.as_bytes();
                let expand = |b: u8| -> Option<u32> {
                    let digit = (b as char).to_digit(16)?;
                    Some((digit << 4) | digit)
                };
                let r = expand(bytes[0])?;
                let g = expand(bytes[1])?;
                let b = expand(bytes[2])?;
                Some((r << 16) | (g << 8) | b)
            }
            _ => None,
        };
    }

    let inner = trimmed
        .strip_prefix("rgb(")
        .or_else(|| trimmed.strip_prefix("rgba("))?
        .strip_suffix(')')?;
    let mut parts = inner.split(',').map(str::trim);
    let r: u32 = parts.next()?.parse::<u8>().ok()?.into();
    let g: u32 = parts.next()?.parse::<u8>().ok()?.into();
    let b: u32 = parts.next()?.parse::<u8>().ok()?.into();
    Some((r << 16) | (g << 8) | b)
}

pub fn resolve_background_rgb(is_dark: bool, theme_color: &str) -> u32 {
    let normalized = config::normalize_theme_color(theme_color);
    match (normalized.as_str(), is_dark) {
        ("oled", true) => 0x00_0000,
        ("oled", false) => 0xFF_FFFF,
        ("nord", true) => 0x2E_3440,
        ("tokyo-night", true) => 0x1A_1B26,
        ("catppuccin", true) => 0x1E_1E2E,
        ("gruvbox", true) => 0x28_2828,
        ("everforest", true) => 0x2D_353B,
        (_, true) => 0x0F_172A,
        (_, false) => 0xF6_F5F2,
    }
}

#[cfg(target_os = "windows")]
fn is_windows_system_dark_mode() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let Ok(personalize) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")
    else {
        return false;
    };
    let Ok(apps_use_light_theme) = personalize.get_value::<u32, _>("AppsUseLightTheme") else {
        return false;
    };
    apps_use_light_theme == 0
}

#[cfg(not(target_os = "windows"))]
fn is_windows_system_dark_mode() -> bool {
    false
}

pub fn resolve_appearance_from_config() -> WindowsAppearance {
    let user_config = config::get_user_config();
    let is_dark = resolve_theme_is_dark(&user_config.theme, is_windows_system_dark_mode());
    WindowsAppearance {
        is_dark,
        background_rgb: resolve_background_rgb(is_dark, &user_config.theme_color),
    }
}

fn current_or_config_appearance() -> WindowsAppearance {
    if let Ok(guard) = LAST_APPEARANCE.lock() {
        if let Some(saved) = *guard {
            return saved;
        }
    }
    resolve_appearance_from_config()
}

pub fn update_saved_appearance(is_dark: bool, background_color: Option<&str>) -> WindowsAppearance {
    let user_config = config::get_user_config();
    let background_rgb = background_color
        .and_then(parse_css_rgb)
        .unwrap_or_else(|| resolve_background_rgb(is_dark, &user_config.theme_color));
    let appearance = WindowsAppearance {
        is_dark,
        background_rgb,
    };
    if let Ok(mut guard) = LAST_APPEARANCE.lock() {
        *guard = Some(appearance);
    }
    appearance
}

#[cfg(target_os = "windows")]
fn dwm_set_window_attribute_fn() -> Option<
    unsafe extern "system" fn(
        hwnd: *mut std::ffi::c_void,
        dw_attribute: u32,
        pv_attribute: *const std::ffi::c_void,
        cb_attribute: u32,
    ) -> i32,
> {
    use std::sync::OnceLock;
    use windows::core::{PCSTR, PCWSTR};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    type FnPtr = unsafe extern "system" fn(
        hwnd: *mut std::ffi::c_void,
        dw_attribute: u32,
        pv_attribute: *const std::ffi::c_void,
        cb_attribute: u32,
    ) -> i32;

    static DWM_FN: OnceLock<Option<FnPtr>> = OnceLock::new();
    *DWM_FN.get_or_init(|| unsafe {
        let dll_name: Vec<u16> = "dwmapi.dll\0".encode_utf16().collect();
        let Ok(module) = LoadLibraryW(PCWSTR(dll_name.as_ptr())) else {
            return None;
        };
        let proc = GetProcAddress(module, PCSTR(c"DwmSetWindowAttribute".as_ptr().cast()));
        proc.map(|addr| std::mem::transmute::<_, FnPtr>(addr))
    })
}

#[cfg(target_os = "windows")]
pub fn apply_appearance_to_window<R: Runtime>(
    window: &WebviewWindow<R>,
    appearance: WindowsAppearance,
) {
    use std::ffi::c_void;

    use crate::modules::logger;

    const DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1: u32 = 19;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: i32 = 2;

    // Do not call `window.set_theme(...)` here: on Windows it pins WebView2's
    // `prefers-color-scheme` and stops tao from forwarding OS theme changes, which
    // breaks the "follow system" theme mode in the frontend.
    let r = ((appearance.background_rgb >> 16) & 0xFF) as u8;
    let g = ((appearance.background_rgb >> 8) & 0xFF) as u8;
    let b = (appearance.background_rgb & 0xFF) as u8;
    if let Err(err) = window.set_background_color(Some(tauri::window::Color(r, g, b, 255))) {
        logger::log_warn(&format!("[Window] 设置 Windows 背景色失败: {}", err));
    }

    let Ok(handle) = window.hwnd() else {
        return;
    };
    let Some(dwm_set_attr) = dwm_set_window_attribute_fn() else {
        return;
    };

    let dark_mode: i32 = i32::from(appearance.is_dark);
    let corner_preference: i32 = DWMWCP_ROUND;

    unsafe {
        let hr = dwm_set_attr(
            handle.0,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark_mode).cast::<c_void>(),
            std::mem::size_of::<i32>() as u32,
        );
        if hr != 0 {
            let _ = dwm_set_attr(
                handle.0,
                DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1,
                (&raw const dark_mode).cast::<c_void>(),
                std::mem::size_of::<i32>() as u32,
            );
        }
        // Preserve native Windows 11 rounded corners when using a frameless window.
        let _ = dwm_set_attr(
            handle.0,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner_preference).cast::<c_void>(),
            std::mem::size_of::<i32>() as u32,
        );
    }
}

#[cfg(not(target_os = "windows"))]
pub fn apply_appearance_to_window<R: Runtime>(
    _window: &WebviewWindow<R>,
    _appearance: WindowsAppearance,
) {
}

pub fn apply_to_window<R: Runtime>(window: &WebviewWindow<R>) {
    let appearance = current_or_config_appearance();
    apply_appearance_to_window(window, appearance);
}

#[cfg(test)]
mod tests {
    use super::{parse_css_rgb, resolve_background_rgb, resolve_theme_is_dark};

    #[test]
    fn resolves_explicit_and_system_themes() {
        assert!(resolve_theme_is_dark("dark", false));
        assert!(resolve_theme_is_dark(" DARK ", false));
        assert!(!resolve_theme_is_dark("light", true));
        assert!(resolve_theme_is_dark("system", true));
        assert!(!resolve_theme_is_dark("system", false));
        assert!(resolve_theme_is_dark("unknown", true));
    }

    #[test]
    fn parses_hex_and_rgb_colors() {
        assert_eq!(parse_css_rgb("#0f172a"), Some(0x0F_172A));
        assert_eq!(parse_css_rgb(" #000 "), Some(0x00_0000));
        assert_eq!(parse_css_rgb("#fff"), Some(0xFF_FFFF));
        assert_eq!(parse_css_rgb("rgb(15, 23, 42)"), Some(0x0F_172A));
        assert_eq!(parse_css_rgb("rgba(15, 23, 42, 0.85)"), Some(0x0F_172A));
        assert_eq!(parse_css_rgb("invalid"), None);
    }

    #[test]
    fn resolves_dark_and_light_theme_pack_colors() {
        assert_eq!(resolve_background_rgb(true, "default"), 0x0F_172A);
        assert_eq!(resolve_background_rgb(false, "default"), 0xF6_F5F2);
        assert_eq!(resolve_background_rgb(true, "nord"), 0x2E_3440);
        assert_eq!(resolve_background_rgb(true, "tokyo-night"), 0x1A_1B26);
        assert_eq!(resolve_background_rgb(true, "catppuccin"), 0x1E_1E2E);
        assert_eq!(resolve_background_rgb(true, "gruvbox"), 0x28_2828);
        assert_eq!(resolve_background_rgb(true, "everforest"), 0x2D_353B);
        assert_eq!(resolve_background_rgb(true, "oled"), 0x00_0000);
        assert_eq!(resolve_background_rgb(false, "oled"), 0xFF_FFFF);
    }
}
