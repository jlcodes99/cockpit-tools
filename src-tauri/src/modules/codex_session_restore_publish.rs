//! Publish restored history without ever overwriting a competing durable file.
use std::{fs, io, path::Path};

pub(super) fn copy_if_absent(
    source: &Path,
    target: &Path,
    validate_staged: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<bool, String> {
    copy_if_absent_with(source, target, validate_staged, || Ok(()))
}

fn copy_if_absent_with(
    source: &Path,
    target: &Path,
    validate_staged: impl FnOnce(&Path) -> Result<(), String>,
    before_publish: impl FnOnce() -> Result<(), String>,
) -> Result<bool, String> {
    if target.symlink_metadata().is_ok() {
        return Ok(false);
    }
    let source_metadata = fs::symlink_metadata(source).map_err(|e| e.to_string())?;
    if !source_metadata.is_file() || source_metadata.file_type().is_symlink() {
        return Err("restored rollout source is not a regular file".into());
    }
    let parent = target
        .parent()
        .ok_or("restored rollout target has no parent")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temp = parent.join(format!(
        ".cockpit-session-restore-{}.tmp",
        uuid::Uuid::new_v4()
    ));
    let result = (|| {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut output = options.open(&temp).map_err(|e| e.to_string())?;
        let mut input = fs::File::open(source).map_err(|e| e.to_string())?;
        let copied = io::copy(&mut input, &mut output).map_err(|e| e.to_string())?;
        let after = input.metadata().map_err(|e| e.to_string())?;
        if copied != source_metadata.len()
            || after.len() != source_metadata.len()
            || after.modified().ok() != source_metadata.modified().ok()
        {
            return Err("restored rollout source changed while copying".into());
        }
        if let Ok(modified) = source_metadata.modified() {
            output.set_modified(modified).map_err(|e| e.to_string())?;
        }
        output.sync_all().map_err(|e| e.to_string())?;
        drop(output);
        validate_staged(&temp)?;
        before_publish()?;
        match fs::hard_link(&temp, target) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            Err(error) => Err(error.to_string()),
        }
    })();
    // Only this private staging name is removed. Published history is monotonic,
    // even if a later index update fails or another writer appends to the target.
    let _ = fs::remove_file(&temp);
    result
}
