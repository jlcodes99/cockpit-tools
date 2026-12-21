// Check the launch target itself. A cached version or a second installation
// cannot establish which login format this process is going to read.
use super::{normalize_antigravity_metadata_root, read_antigravity_root_file_metadata};
use crate::modules::process;
use std::time::Duration;

#[derive(Clone, Copy)]
enum Client {
    Desktop,
    Ide,
}

impl Client {
    fn check(self, version: Option<&str>) -> Result<(), String> {
        let (minimum, code) = match self {
            Self::Desktop => ((2, 42, 0), "ANTIGRAVITY_DESKTOP_OUTDATED"),
            Self::Ide => ((2, 7, 0), "ANTIGRAVITY_IDE_OUTDATED"),
        };
        let (_, actual) = version
            .and_then(|v| crate::modules::parse_antigravity_version(v.as_bytes()))
            .ok_or("ANTIGRAVITY_VERSION_UNKNOWN")?;
        if actual < minimum {
            return Err(code.into());
        }
        Ok(())
    }

    fn verify(self) -> Result<(), String> {
        let (path, target) = match self {
            Self::Desktop => (
                process::resolve_antigravity_legacy_launch_path()?,
                "antigravity",
            ),
            Self::Ide => (
                process::resolve_antigravity_launch_path()?,
                "antigravity_ide",
            ),
        };
        let root =
            normalize_antigravity_metadata_root(&path).ok_or("ANTIGRAVITY_VERSION_UNKNOWN")?;
        let mut version =
            read_antigravity_root_file_metadata(&root, Some(target)).map(|v| v.version);
        if version.is_none() && matches!(self, Self::Desktop) {
            version = super::antigravity_desktop_version_at(&root);
        }
        self.check(version.as_deref())
    }

    async fn ensure(self) -> Result<(), String> {
        tokio::time::timeout(
            Duration::from_secs(6),
            tokio::task::spawn_blocking(move || self.verify()),
        )
        .await
        .map_err(|_| "ANTIGRAVITY_VERSION_UNKNOWN")?
        .map_err(|error| error.to_string())?
    }
}

pub(crate) async fn desktop() -> Result<(), String> {
    Client::Desktop.ensure().await
}

pub(crate) async fn ide() -> Result<(), String> {
    Client::Ide.ensure().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_minimums_and_unknown_versions() {
        assert_eq!(
            Client::Desktop.check(Some("2.41.99")).unwrap_err(),
            "ANTIGRAVITY_DESKTOP_OUTDATED"
        );
        assert_eq!(
            Client::Ide.check(Some("2.6.9")).unwrap_err(),
            "ANTIGRAVITY_IDE_OUTDATED"
        );
        for (client, version) in [
            (Client::Desktop, "2.42.0"),
            (Client::Ide, "2.7.0"),
            (Client::Ide, "2.10.0"),
            (Client::Desktop, "3.0.0"),
        ] {
            client.check(Some(version)).unwrap();
            assert_eq!(
                client.check(None).unwrap_err(),
                "ANTIGRAVITY_VERSION_UNKNOWN"
            );
            assert!(client.check(Some("unknown")).is_err());
        }
    }
}
