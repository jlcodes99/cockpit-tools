fn linux_is_appimage_launch_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.to_string_lossy().eq_ignore_ascii_case("appimage"))
        || crate::commands::system::antigravity_linux_asar::is_appimage_file(path)
}

fn linux_appimage_env_matches(proc_dir: &Path, app_dir: &str, expected_launch: &str) -> Option<bool> {
    let bytes = std::fs::read(proc_dir.join("environ")).ok()?;
    let get = |key: &[u8]| bytes.split(|b| *b == 0).find_map(|entry| {
        std::str::from_utf8(entry.strip_prefix(key)?).ok().filter(|v| !v.is_empty())
    });
    let appimage = get(b"APPIMAGE=")?;
    let appdir = get(b"APPDIR=")?;
    Some(normalize_path_for_compare(appdir) == normalize_path_for_compare(app_dir)
        && antigravity_executable_paths_match(expected_launch, appimage))
}

fn linux_appimage_mountinfo_matches(
    mountinfo: &str,
    app_dir: &Path,
    expected_launch: &str,
) -> bool {
    let Some(expected_name) = Path::new(expected_launch)
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
    else {
        return false;
    };
    let app_dir_norm = normalize_path_for_compare(&app_dir.to_string_lossy());
    let expected_fs_type = format!("fuse.{expected_name}");
    mountinfo.lines().any(|line| {
        let Some((left, right)) = line.split_once(" - ") else {
            return false;
        };
        let Some(mount_point) = left.split_whitespace().nth(4) else {
            return false;
        };
        if normalize_path_for_compare(mount_point) != app_dir_norm {
            return false;
        }
        let mut right_fields = right.split_whitespace();
        let fs_type = right_fields.next().unwrap_or_default().to_ascii_lowercase();
        let source = right_fields.next().unwrap_or_default().to_ascii_lowercase();
        fs_type == expected_fs_type || source == expected_name
    })
}

fn linux_proc_appimage_main_matches_expected_launch(
    proc_dir: &Path,
    proc_root: &Path,
    exe_path: &str,
    expected_launch: &str,
) -> bool {
    let exe = Path::new(exe_path);
    let Some(app_dir) = exe.parent() else {
        return false;
    };
    let Some(file_name) = exe
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
    else {
        return false;
    };
    if !matches!(file_name.as_str(), "antigravity-app" | "antigravity" | "electron") {
        return false;
    }
    let app_dir_str = app_dir.to_string_lossy();
    // 1. Direct environ (when Chromium has not zeroed /proc/<pid>/environ).
    if let Some(matches) = linux_appimage_env_matches(proc_dir, &app_dir_str, expected_launch) {
        return matches;
    }
    // 2. Child environ (Electron zeroes its main environ; language_server retains APPIMAGE/APPDIR).
    let mut conflicting_identity = false;
    if let Ok(tasks) = std::fs::read_dir(proc_dir.join("task")) {
        for task in tasks.flatten() {
            let Ok(children) = std::fs::read_to_string(task.path().join("children")) else {
                continue;
            };
            for pid in children.split_whitespace().filter(|s| s.bytes().all(|b| b.is_ascii_digit())) {
                match linux_appimage_env_matches(&proc_root.join(pid), &app_dir_str, expected_launch) {
                    Some(true) => return true,
                    Some(false) => conflicting_identity = true,
                    None => {}
                }
            }
        }
    }
    if conflicting_identity {
        return false;
    }
    // 3. Startup fallback before child spawns: verify /.mount_* + mountinfo.
    app_dir
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with(".mount_"))
        && app_dir.join("AppRun").is_file()
        && std::fs::read_to_string(proc_root.join("self/mountinfo"))
            .is_ok_and(|info| linux_appimage_mountinfo_matches(&info, app_dir, expected_launch))
}

fn linux_process_matches_expected_launch(
    proc_dir: &Path,
    proc_root: &Path,
    exe_path: &str,
    expected_launch: &str,
    appimage: bool,
) -> bool {
    if exe_path.is_empty() {
        return false;
    }
    if appimage {
        linux_proc_appimage_main_matches_expected_launch(proc_dir, proc_root, exe_path, expected_launch)
    } else {
        antigravity_executable_paths_match(expected_launch, exe_path)
    }
}

fn collect_antigravity_process_entries_from_proc(
    proc_root: &Path,
    expected_launch: &str,
) -> Vec<(u32, Option<String>)> {
    let mut result = Vec::new();
    let entries = match std::fs::read_dir(proc_root) {
        Ok(value) => value,
        Err(_) => return result,
    };
    // Probe the selected executable once, not for every process under /proc.
    let appimage = linux_is_appimage_launch_path(Path::new(expected_launch));
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let pid_str = file_name.to_string_lossy();
        if !pid_str.chars().all(|ch| ch.is_ascii_digit()) {
            continue;
        }
        let pid = match pid_str.parse::<u32>() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let process_dir = entry.path();
        let cmdline = match std::fs::read(process_dir.join("cmdline")) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let args = linux_proc_cmdline_args(&cmdline);
        if args.is_empty() {
            continue;
        }
        let exe_path = std::fs::read_link(process_dir.join("exe"))
            .ok()
            .and_then(|path| path.to_str().map(str::to_string))
            .unwrap_or_default();
        let exe_path_lower = exe_path.to_lowercase();
        let expected_executable_match =
            linux_process_matches_expected_launch(&process_dir, proc_root, &exe_path, expected_launch, appimage);
        if !is_linux_antigravity_process_candidate_from_tokens(
            &args,
            &exe_path_lower,
            expected_executable_match,
        ) {
            continue;
        }
        if !expected_executable_match
            && !linux_antigravity_external_runtime_matches_expected_launch(&args, expected_launch)
        {
            continue;
        }
        let dir = extract_user_data_dir_from_tokens(&args);
        result.push((pid, dir));
    }
    result
}

fn read_linux_process_entry(
    pid: u32,
    expected_launch: &str,
    allowed_user_data_dirs: &HashSet<String>,
    allow_missing_user_data_dir: bool,
) -> Option<(u32, Option<String>)> {
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args = linux_proc_cmdline_args(&cmdline);
    if args.is_empty() {
        return None;
    }
    let exe_path = std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()?
        .to_str()?
        .to_string();
    if exe_path.is_empty() {
        return None;
    }
    let expected_executable_match = linux_process_matches_expected_launch(
        &PathBuf::from(format!("/proc/{pid}")),
        Path::new("/proc"),
        &exe_path,
        expected_launch,
        linux_is_appimage_launch_path(Path::new(expected_launch)),
    );
    if !is_linux_antigravity_process_candidate_from_tokens(
        &args,
        &exe_path.to_ascii_lowercase(),
        expected_executable_match,
    ) {
        return None;
    }
    if !expected_executable_match
        && !linux_antigravity_external_runtime_matches_expected_launch(&args, expected_launch)
    {
        return None;
    }
    let user_data_dir = extract_user_data_dir_from_tokens(&args);
    if !persisted_linux_antigravity_identity_matches(
        expected_launch,
        &exe_path,
        user_data_dir.as_deref(),
        allowed_user_data_dirs,
        allow_missing_user_data_dir,
    ) {
        return None;
    }
    Some((pid, user_data_dir))
}

fn linux_antigravity_external_runtime_pid_matches_expected_launch(
    pid: u32,
    expected_launch: &str,
) -> bool {
    let Ok(cmdline) = std::fs::read(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    let args = linux_proc_cmdline_args(&cmdline);
    linux_antigravity_external_runtime_matches_expected_launch(&args, expected_launch)
}

fn append_persisted_linux_antigravity_pid(
    entries: &mut Vec<(u32, Option<String>)>,
    last_pid: Option<u32>,
    expected_launch: Option<&str>,
    allowed_user_data_dirs: &HashSet<String>,
    allow_missing_user_data_dir: bool,
) {
    let (Some(pid), Some(expected_launch)) = (last_pid, expected_launch) else {
        return;
    };
    if entries.iter().any(|(entry_pid, _)| *entry_pid == pid) {
        return;
    }
    if let Some(entry) = read_linux_process_entry(
        pid,
        expected_launch,
        allowed_user_data_dirs,
        allow_missing_user_data_dir,
    ) {
        entries.push(entry);
    }
}

#[cfg(test)]
mod linux_antigravity_layout_tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    fn write_proc_entry(
        proc_root: &Path,
        pid: u32,
        exe: &Path,
        cmdline: &[u8],
        environ: &[u8],
    ) -> PathBuf {
        let dir = proc_root.join(pid.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        symlink(exe, dir.join("exe")).unwrap();
        std::fs::write(dir.join("cmdline"), cmdline).unwrap();
        std::fs::write(dir.join("environ"), environ).unwrap();
        dir
    }

    #[test]
    fn matches_appimage_main_and_filters_setproctitle_helpers_ls_and_fuse() {
        let tmp = tempfile::tempdir().unwrap();
        let appimage = tmp.path().join("Antigravity.AppImage");
        std::fs::write(&appimage, b"stub").unwrap();
        let mount_dir = tmp.path().join(".mount_AntigrTEST");
        let ls_dir = mount_dir.join("resources/bin");
        std::fs::create_dir_all(&ls_dir).unwrap();
        std::fs::write(mount_dir.join("AppRun"), b"#!/bin/sh\n").unwrap();
        let main_exe = mount_dir.join("antigravity-app");
        let ls_exe = ls_dir.join("language_server");
        std::fs::write(&main_exe, b"bin").unwrap();
        std::fs::write(&ls_exe, b"bin").unwrap();

        let proc_root = tmp.path().join("proc");
        std::fs::create_dir_all(&proc_root).unwrap();
        let expected = appimage.to_string_lossy().into_owned();
        let env = format!("APPIMAGE={expected}\0APPDIR={}\0", mount_dir.to_string_lossy());

        // Main process with zeroed environ and space-joined setproctitle cmdline.
        let main_cmd = format!("{} --reuse-window\0", main_exe.to_string_lossy());
        let main_dir = write_proc_entry(&proc_root, 100, &main_exe, main_cmd.as_bytes(), &[0u8; 64]);
        let task_dir = main_dir.join("task/100");
        std::fs::create_dir_all(&task_dir).unwrap();
        std::fs::write(task_dir.join("children"), "101 102 103").unwrap();

        // Space-joined setproctitle helpers (actual Linux Chromium behavior).
        let zygote_cmd = format!("{} --type=zygote --no-zygote-sandbox\0", main_exe.to_string_lossy());
        write_proc_entry(&proc_root, 101, &main_exe, zygote_cmd.as_bytes(), &[0u8; 64]);
        let gpu_cmd = format!("{} --type=gpu-process --ozone-platform=wayland\0", main_exe.to_string_lossy());
        write_proc_entry(&proc_root, 102, &main_exe, gpu_cmd.as_bytes(), &[0u8; 64]);
        // Bundled language_server retaining APPIMAGE/APPDIR.
        write_proc_entry(&proc_root, 103, &ls_exe, b"language_server\0--standalone\0", env.as_bytes());
        // FUSE daemon pointing directly to the AppImage file.
        write_proc_entry(&proc_root, 104, &appimage, format!("{expected}\0").as_bytes(), b"");

        assert_eq!(
            collect_antigravity_process_entries_from_proc(&proc_root, &expected),
            vec![(100, None)]
        );

        let mountinfo = "184 75 0:78 / /tmp/.mount_AntigrX ro - fuse.Antigravity.AppImage Antigravity.AppImage ro\n";
        // Two different AppImages can have the same basename.
        let other = tmp.path().join("other/Antigravity.AppImage");
        std::fs::create_dir_all(proc_root.join("self")).unwrap();
        let mounted = format!("184 75 0:78 / {} ro - fuse.Antigravity.AppImage Antigravity.AppImage ro\n", mount_dir.display());
        std::fs::write(proc_root.join("self/mountinfo"), mounted).unwrap();
        assert!(collect_antigravity_process_entries_from_proc(&proc_root, &other.to_string_lossy()).is_empty());
        assert!(linux_appimage_mountinfo_matches(
            mountinfo,
            Path::new("/tmp/.mount_AntigrX"),
            "/opt/custom/Antigravity.AppImage",
        ));
    }

    #[test]
    fn resolves_deb_and_tarball_dirs_and_matches_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        for dir_name in ["Antigravity", "Antigravity-x64"] {
            let install_dir = tmp.path().join(dir_name);
            std::fs::create_dir_all(&install_dir).unwrap();
            let bin = install_dir.join("antigravity-app");
            std::fs::write(&bin, b"#!/bin/sh\n").unwrap();
            let mut perms = std::fs::metadata(&bin).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&bin, perms).unwrap();
            assert_eq!(
                resolve_linux_antigravity_legacy_exec_path(&install_dir).ok(),
                Some(bin.clone())
            );
            if dir_name == "Antigravity" {
                let alt = tmp.path().join("etc/alternatives/antigravity-app");
                let usr = tmp.path().join("usr/bin/antigravity-app");
                std::fs::create_dir_all(alt.parent().unwrap()).unwrap();
                std::fs::create_dir_all(usr.parent().unwrap()).unwrap();
                symlink(&bin, &alt).unwrap();
                symlink(&alt, &usr).unwrap();
                assert!(antigravity_executable_paths_match(
                    &usr.to_string_lossy(),
                    &bin.to_string_lossy()
                ));
            }
        }
    }
}
