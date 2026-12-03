//! Copy client profile content without making NTFS EFS metadata a prerequisite.
use std::fs;
use std::io;
use std::path::Path;

pub(crate) fn copy_profile_file(source: &Path, target: &Path) -> io::Result<u64> {
    let result = fs::copy(source, target);
    #[cfg(windows)]
    return recover_efs_copy(source, target, result);
    #[cfg(not(windows))]
    result
}

#[cfg(windows)]
fn recover_efs_copy(source: &Path, target: &Path, result: io::Result<u64>) -> io::Result<u64> {
    match result {
        // CopyFile may fail to reproduce Application Protected EFS attributes
        // outside AppData even though this user can read the source content.
        // Sharing violations and access denied must continue to fail normally.
        Err(error) if error.raw_os_error() == Some(6000) => {
            if source == target
                || fs::canonicalize(source)
                    .ok()
                    .zip(fs::canonicalize(target).ok())
                    .is_some_and(|(source, target)| source == target)
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "profile copy source equals target",
                ));
            }
            let mut input = fs::File::open(source)?;
            let mut output = fs::File::create(target)?;
            // io::copy streams bounded chunks; it does not load a profile DB into memory.
            let copied = io::copy(&mut input, &mut output)?;
            output.sync_all()?;
            Ok(copied)
        }
        other => other,
    }
}
