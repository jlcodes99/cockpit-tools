//! Reload only the service owned by the selected default client. An integrated
//! terminal can contain another agy, including an independently logged-in CLI.
use super::{diag, SwitchTarget};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use sysinfo::{
    Pid, Process, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System, UpdateKind,
};

fn service(target: SwitchTarget, exe: &Path, args: &[OsString]) -> bool {
    let Some(name) = exe.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let flag = |s: &str| args.iter().any(|arg| arg == s);
    let option = |s: &str| {
        args.iter().enumerate().find_map(|(i, arg)| {
            if arg == s {
                args.get(i + 1)?.to_str()
            } else {
                arg.to_str()?.strip_prefix(s)?.strip_prefix('=')
            }
        })
    };
    if option("--app_data_dir") != Some("antigravity") {
        return false;
    }
    match target {
        SwitchTarget::Desktop => {
            name.eq_ignore_ascii_case("language_server")
                && flag("--standalone")
                && option("--subclient_type") == Some("hub")
                && !flag("--persistent_mode")
                && !flag("--headless")
        }
        SwitchTarget::Ide => {
            name.eq_ignore_ascii_case("agy")
                && flag("--hub")
                && option("--hub-port")
                    .and_then(|v| v.parse::<u16>().ok())
                    .is_some()
        }
        SwitchTarget::Cli => false,
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Identity {
    pid: Pid,
    started: u64,
    exe: PathBuf,
}

fn identity(process: &Process) -> Option<Identity> {
    if process.status() == ProcessStatus::Zombie {
        return None;
    }
    Some(Identity {
        pid: process.pid(),
        started: process.start_time(),
        exe: process.exe()?.to_owned(),
    })
}

fn owned(system: &System, child: &Process, root: &Identity) -> bool {
    let mut current = child;
    for _ in 0..12 {
        let Some(parent) = current.parent().and_then(|id| system.process(id)) else {
            return false;
        };
        if parent.start_time() > current.start_time() {
            return false;
        }
        if parent.pid() == root.pid {
            return identity(parent).as_ref() == Some(root);
        }
        // IDE extension hosts run in Electron helpers. Never descend into a shell
        // or an independent nested app, even when its service has matching flags.
        let Some(exe) = parent.exe() else {
            return false;
        };
        let helper = exe
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if exe != root.exe && !helper.starts_with("antigravity ide helper") {
            return false;
        }
        if !parent
            .cmd()
            .iter()
            .any(|v| v.to_str().is_some_and(|a| a.starts_with("--type=")))
        {
            return false;
        }
        current = parent;
    }
    false
}

fn snapshot(root: Pid, target: SwitchTarget) -> Option<(System, Identity, Vec<Identity>)> {
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let mut ids = vec![root];
    for p in system.processes().values() {
        if !p.name().eq_ignore_ascii_case("agy")
            && !p.name().eq_ignore_ascii_case("agy.exe")
            && !p
                .name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .starts_with("language_server")
        {
            continue;
        }
        let mut current = p;
        let mut branch = Vec::new();
        for _ in 0..12 {
            branch.push(current.pid());
            let Some(parent) = current.parent().and_then(|id| system.process(id)) else {
                break;
            };
            if parent.pid() == root {
                ids.extend(branch);
                break;
            }
            current = parent;
        }
    }
    ids.sort_unstable();
    ids.dedup();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&ids),
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always),
    );
    let main = identity(system.process(root)?)?;
    let children = ids
        .iter()
        .filter_map(|id| system.process(*id))
        .filter(|p| {
            p.pid() != root
                && p.exe().is_some_and(|exe| service(target, exe, p.cmd()))
                && owned(&system, p, &main)
        })
        .filter_map(identity)
        .collect();
    Some((system, main, children))
}

pub(super) struct Reload {
    target: SwitchTarget,
    root: Identity,
    children: Vec<Identity>,
}

impl Reload {
    pub(super) fn capture(pid: u32, target: SwitchTarget) -> Option<Self> {
        let (_, root, children) = snapshot(Pid::from_u32(pid), target)?;
        diag::event(format_args!(
            "stage=reload_probe services={}",
            children.len()
        ));
        (!children.is_empty()).then_some(Self {
            target,
            root,
            children,
        })
    }

    pub(super) fn run(&self) -> bool {
        let Some((system, root, current)) = snapshot(self.root.pid, self.target) else {
            return false;
        };
        if self.root != root || current != self.children {
            return false;
        }
        for child in &current {
            if !system.process(child.pid).is_some_and(|p| p.kill()) {
                return false;
            }
        }
        // The official desktop supervisor waits two seconds after an exit.
        // Do not send another signal when its own restart budget is exhausted.
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(400));
            let Some((_, main, next)) = snapshot(root.pid, self.target) else {
                return false;
            };
            if main != root {
                return false;
            }
            if replaced(&current, &next) {
                return true;
            }
        }
        false
    }
}

fn replaced(previous: &[Identity], current: &[Identity]) -> bool {
    !previous.is_empty()
        && current.len() >= previous.len()
        && current.iter().all(|child| !previous.contains(child))
        && previous
            .iter()
            .all(|old| current.iter().any(|new| new.exe == old.exe))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_supervised_services_match() {
        let ide = ["--hub", "--hub-port=56123", "--app_data_dir=antigravity"].map(OsString::from);
        let desktop = [
            "--standalone",
            "--subclient_type",
            "hub",
            "--app_data_dir",
            "antigravity",
        ]
        .map(OsString::from);
        assert!(service(SwitchTarget::Ide, Path::new("agy.exe"), &ide));
        assert!(service(
            SwitchTarget::Desktop,
            Path::new("language_server"),
            &desktop
        ));
        assert!(!service(SwitchTarget::Ide, Path::new("agy"), &ide[1..]));
        assert!(!service(SwitchTarget::Desktop, Path::new("agy"), &ide));
        assert!(!service(SwitchTarget::Cli, Path::new("agy"), &ide));
        let mut isolated = ide;
        isolated[2] = "--app_data_dir=antigravity-cli".into();
        assert!(!service(SwitchTarget::Ide, Path::new("agy"), &isolated));
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn supervised_fixture_restarts_only_the_target_service() {
        use std::io::Read;
        use std::os::unix::process::ExitStatusExt;
        use std::process::{Command, Stdio};
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("language_server");
        let source = dir.path().join("fixture.rs");
        std::fs::write(
            &source,
            r#"
            fn main() {
                println!("ready");
                std::io::stdin().read_line(&mut String::new()).unwrap();
            }
        "#,
        )
        .unwrap();
        assert!(Command::new("rustc")
            .arg(&source)
            .arg("-o")
            .arg(&binary)
            .status()
            .unwrap()
            .success());
        let start = move |app: &str| {
            let mut child = Command::new(&binary)
                .args([
                    "--standalone",
                    "--subclient_type",
                    "hub",
                    "--app_data_dir",
                    app,
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut ready = [0; 5];
            child.stdout.take().unwrap().read_exact(&mut ready).unwrap();
            assert_eq!(&ready, b"ready");
            child
        };
        let mut other = start("antigravity-cli");
        let mut original = start("antigravity");
        let root = std::process::id();
        let reload = Reload::capture(root, SwitchTarget::Desktop).unwrap();
        assert_eq!(reload.children.len(), 1);
        assert_eq!(reload.children[0].pid.as_u32(), original.id());
        let supervisor = std::thread::spawn(move || {
            let end = Instant::now() + Duration::from_secs(10);
            while original.try_wait().unwrap().is_none() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(30));
            }
            assert_eq!(
                original.try_wait().unwrap().unwrap().signal(),
                Some(libc::SIGKILL)
            );
            start("antigravity")
        });
        assert!(reload.run());
        let mut new = supervisor.join().unwrap();
        assert!(other.try_wait().unwrap().is_none());
        drop(other.stdin.take());
        drop(new.stdin.take());
        other.wait().unwrap();
        new.wait().unwrap();
    }

    #[test]
    fn replacement_requires_all_old_workers_to_exit() {
        let process = |id, started| Identity {
            pid: Pid::from_u32(id),
            started,
            exe: "agy".into(),
        };
        let old = [process(1, 1), process(2, 1)];
        assert!(!replaced(&old, &[process(1, 1), process(3, 2)]));
        assert!(!replaced(&old, &[process(1, 2)]));
        assert!(replaced(&old, &[process(1, 2), process(3, 2)]));
    }
}
