// Process 模块统一入口。
// 各分片按启动候选、路径解析、进程识别、关闭生命周期和平台启动职责组织，
// 通过 include! 保持原模块作用域，调用方无需改变。
include!("process_launch_candidates.rs");
include!("process_codex_launch_proxy.rs");
include!("process_passive_wsl.rs");
include!("process_path_resolution.rs");
include!("process_workbuddy_launch_path.rs");
include!("process_codex_path_recovery.rs");
include!("process_codex_windows_launch.rs");
include!("process_codex_windows_default_launch.rs");
include!("process_codex_launch_confirmation.rs");
#[cfg(any(test, target_os = "windows"))]
#[path = "process_codex_package_launcher.rs"]
pub(crate) mod codex_package_launcher;
include!("process_codex_app_server.rs");
#[cfg(target_os = "macos")]
include!("process_antigravity_macos.rs");
include!("process_detection_matching.rs");
#[path = "process_antigravity_restart.rs"]
mod antigravity_restart;
pub(crate) use antigravity_restart::{
    antigravity_launch_profile_overrides_extra, antigravity_process_exited,
    antigravity_process_start_time, capture_antigravity_restart_target,
    effective_antigravity_user_data_dir, has_antigravity_debug_switch,
    is_antigravity_desktop_port_listener_owned, is_antigravity_restart_target_running,
    last_extra_user_data_dir, merge_preserved_debug_args_for_launch, normalize_profile_key_exact,
    probe_antigravity_composer_session_token, probe_antigravity_desktop_port_owner,
    resolve_antigravity_launch_profile, snapshot_antigravity_restart_debug_args,
    snapshot_antigravity_restart_debug_args_for_target, ComposerSessionTokenProbe,
    DesktopPortOwnerProbe, ExtraUserDataDir, SafeDebugArgs,
};
#[cfg(any(test, target_os = "windows"))]
#[path = "process_codex_probe_cache.rs"]
mod codex_probe_cache;
include!("process_close_lifecycle.rs");
include!("process_codex_runtime.rs");
include!("process_codex_proxy_snapshot.rs");
include!("process_editor_launch.rs");

include!("process_tests.rs");
