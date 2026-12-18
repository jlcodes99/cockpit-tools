use std::path::Path;

pub(super) struct TrayIconDir(tempfile::TempDir);

impl tauri::Resource for TrayIconDir {}

impl TrayIconDir {
    pub(super) fn new(runtime_dir: Option<&Path>) -> std::io::Result<Self> {
        let mut builder = tempfile::Builder::new();
        builder.prefix("cockpit-tools-tray-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }

        // Prefer the user's runtime directory. A stale XDG_RUNTIME_DIR should
        // still allow a private directory in the system temporary location.
        if let Some(root) = runtime_dir {
            if let Ok(dir) = builder.tempdir_in(root) {
                return Ok(Self(dir));
            }
        }
        builder.tempdir().map(Self)
    }

    pub(super) fn path(&self) -> &Path {
        self.0.path()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn same_id_trays_survive_each_others_cleanup() {
        let runtime = tempfile::tempdir().unwrap();
        let first = TrayIconDir::new(Some(runtime.path())).unwrap();
        let second = TrayIconDir::new(Some(runtime.path())).unwrap();
        assert_eq!(first.path().parent(), Some(runtime.path()));
        assert_ne!(first.path(), second.path());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(first.path()).unwrap().permissions().mode() & 0o077,
                0
            );
        }

        let name = format!("tray-icon-{}-0.png", super::super::TRAY_ID);
        let first_icon = first.path().join(&name);
        let second_icon = second.path().join(&name);
        fs::write(&first_icon, b"first").unwrap();
        fs::write(&second_icon, b"second").unwrap();
        let mut resources = tauri::ResourceTable::default();
        resources.add(first);
        drop(second);
        assert!(!second_icon.parent().unwrap().exists());
        assert_eq!(fs::read(&first_icon).unwrap(), b"first");
        drop(resources);
        assert!(!first_icon.parent().unwrap().exists());
    }

    #[test]
    fn unusable_runtime_dir_falls_back_and_unregistered_dir_is_removed() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let dir = TrayIconDir::new(Some(file.path())).unwrap();
        let path = dir.path().to_owned();
        assert!(path.is_dir());
        drop(dir);
        assert!(!path.exists());
    }
}
