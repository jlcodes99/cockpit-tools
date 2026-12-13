use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

// File metadata is a cheap change signal. Recheck periodically even on file
// systems with coarse timestamps or delayed modification-time updates.
pub(super) const SQLITE_METADATA_RECHECK: Duration = Duration::from_secs(30);

#[derive(Clone, PartialEq, Eq)]
pub(super) struct SqliteFileStamp {
    database: Option<FileStamp>,
    wal: Option<FileStamp>,
}

impl SqliteFileStamp {
    pub(super) fn read(path: &Path) -> io::Result<Self> {
        let mut wal = path.as_os_str().to_os_string();
        wal.push("-wal");
        Ok(Self {
            database: FileStamp::read(path)?,
            wal: FileStamp::read(Path::new(&wal))?,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
struct FileStamp {
    length: u64,
    modified: SystemTime,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

impl FileStamp {
    fn read(path: &Path) -> io::Result<Option<Self>> {
        let metadata = match fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Some(Self {
            length: metadata.len(),
            modified: metadata.modified()?,
            #[cfg(unix)]
            identity: (
                metadata.dev(),
                metadata.ino(),
                metadata.ctime(),
                metadata.ctime_nsec(),
            ),
        }))
    }
}
