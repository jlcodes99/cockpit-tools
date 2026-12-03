//! 进程生命周期钩子的 cockpit-core 版（no-op）。
//!
//! `process_timeout.rs` 在 cockpit-core 与 src-tauri 之间以 `#[path]` 共享同一份源码。
//! src-tauri 有真实的 `app_lifecycle`（关机期间禁止起子进程）；cockpit-core（CLI 侧）
//! 没有应用生命周期概念，因此这里提供同签名的 no-op 实现，保证两处都能编译。

/// 与 src-tauri 版同名的空守卫。
pub struct ProcessSpawnGuard;

/// no-op：总是允许启动子进程。
pub fn acquire_process_spawn_guard(_program: &str) -> std::io::Result<ProcessSpawnGuard> {
    Ok(ProcessSpawnGuard)
}
