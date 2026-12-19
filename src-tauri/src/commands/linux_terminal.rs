use std::env;
use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

pub(super) fn command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    configure(&mut cmd);
    cmd
}

pub(super) fn configure(cmd: &mut Command) {
    if env::var_os("APPIMAGE").is_none() {
        return;
    }
    if let (Some(dir), Some(paths)) = (env::var_os("APPDIR"), env::var_os("LD_LIBRARY_PATH")) {
        remove_bundled_libraries(cmd, Path::new(&dir), &paths);
    }
}

// Host terminals can require newer symbols than the AppImage's bundled libraries
// provide. Filter the child's search path before the dynamic loader runs.
fn remove_bundled_libraries(cmd: &mut Command, appdir: &Path, paths: &OsStr) {
    if !appdir.is_absolute() || appdir.parent().is_none() {
        return;
    }
    let mut dirs: Vec<_> = env::split_paths(paths).collect();
    let original_len = dirs.len();
    dirs.retain(|dir| !dir.starts_with(appdir));
    if dirs.len() == original_len {
        return;
    }
    if dirs.iter().all(|dir| dir.as_os_str().is_empty()) {
        cmd.env_remove("LD_LIBRARY_PATH");
    } else if let Ok(filtered) = env::join_paths(dirs) {
        cmd.env("LD_LIBRARY_PATH", filtered);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terminal(paths: &str) -> Command {
        let mut cmd = Command::new("konsole");
        remove_bundled_libraries(&mut cmd, Path::new("/tmp/app"), OsStr::new(paths));
        cmd
    }

    #[test]
    fn preserves_host_search_order_and_similarly_named_directories() {
        let cmd = terminal("/tmp/app/usr/lib:/opt/lib:/tmp/app/lib64:/tmp/app-other/lib");
        let expected = OsStr::new("/opt/lib:/tmp/app-other/lib");
        assert_eq!(
            cmd.get_envs().collect::<Vec<_>>(),
            [(OsStr::new("LD_LIBRARY_PATH"), Some(expected))]
        );
    }

    #[test]
    fn unsets_bundled_only_path_even_with_a_trailing_separator() {
        let cmd = terminal("/tmp/app/usr/lib:/tmp/app/lib:");
        assert_eq!(
            cmd.get_envs().next(),
            Some((OsStr::new("LD_LIBRARY_PATH"), None))
        );
    }

    #[test]
    fn leaves_unrelated_paths_inherited() {
        assert_eq!(terminal("/opt/lib:/usr/lib").get_envs().count(), 0);
    }
}
