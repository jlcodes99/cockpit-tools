use super::common::{match_saved_window, same_path, saved_windows, ssh_route, ActiveTarget};
use std::path::Path;
use sysinfo::{Process, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

pub(super) fn active_targets() -> Vec<ActiveTarget> {
    let Some(app) = crate::modules::process::detect_antigravity_legacy_exec_path() else {
        return Vec::new();
    };
    let Some(windows) = saved_windows() else {
        return Vec::new();
    };
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always),
    );
    let mut targets: Vec<_> = system
        .processes()
        .values()
        .filter_map(|process| target_for_process(process, &system, &app, &windows))
        .filter(|target| {
            std::net::TcpStream::connect_timeout(
                &std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, target.socks_port)),
                std::time::Duration::from_millis(100),
            )
            .is_ok()
        })
        .collect();
    targets.sort_by(|left, right| left.label.cmp(&right.label).then(left.id.cmp(&right.id)));
    targets.dedup_by(|left, right| left.id == right.id);
    targets
}

fn target_for_process(
    process: &Process,
    system: &System,
    app: &Path,
    windows: &[super::common::SavedWindow],
) -> Option<ActiveTarget> {
    let ssh = process.exe()?;
    let parent = system.process(process.parent()?)?;
    if !ssh.file_name()?.eq_ignore_ascii_case("ssh.exe") || !same_path(parent.exe()?, app) {
        return None;
    }
    let route = ssh_route(process.cmd())?;
    let (id, label) = match_saved_window(&route, windows)?;
    Some(ActiveTarget::new(
        id,
        label,
        route.socks_port,
        ssh.to_owned(),
        app.to_owned(),
        route,
    ))
}
