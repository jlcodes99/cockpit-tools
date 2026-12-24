#[cfg(windows)]
#[path = "modules/codex_cua_proxy.rs"]
mod codex_cua_proxy;
#[cfg(windows)]
pub fn recover_codex_cua_proxy() {
    codex_cua_proxy::cleanup();
}

pub mod error;
pub mod models;
pub mod modules;
pub mod utils;

pub fn hello() {
    println!("Hello from cockpit-core!");
}

// Global AppHandle mock for library mode if needed, or better: decouple logic.
#[cfg(feature = "desktop")]
pub fn get_app_handle() -> Option<&'static tauri::AppHandle> {
    None
}
