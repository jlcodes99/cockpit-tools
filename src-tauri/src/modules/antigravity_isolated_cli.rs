//! Persistent, per-account homes for the interactive CLI. Never use the shared
//! credential writer or change the desktop/IDE current account here.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::Account;
use crate::modules::antigravity_credential::{
    write_cli_profile_token, CLI_TOKEN_FILE, CLI_UNIFIED_SESSION_FILE, CLI_UNIFIED_TOKEN_FILE,
};
pub(crate) use crate::modules::t3code_provider_bindings::antigravity_identity::FORCE_PROFILE_TOKEN;

const PROFILE_ERROR: &str = "ANTIGRAVITY_CLI_PROFILE_FAILED";

pub(crate) fn home(data: &Path, id: &str) -> PathBuf {
    data.join("antigravity_cli_profiles")
        .join(format!("{:x}", Sha256::digest(id.as_bytes())))
}

// Check each component before descending, including when removing a token.
// Never follow a link or Windows junction into the default profile.
fn profile(data: &Path, id: &str, create: bool) -> io::Result<PathBuf> {
    let home = home(data, id);
    let gemini = home.join(".gemini");
    let profile = gemini.join("antigravity-cli");
    if !data.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    for path in [
        home.parent().expect("profile root"),
        &home,
        &gemini,
        &profile,
    ] {
        if create {
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            if let Err(error) = builder.create(path) {
                if error.kind() != io::ErrorKind::AlreadyExists {
                    return Err(error);
                }
            }
        }
        let meta = path.symlink_metadata()?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(io::ErrorKind::InvalidInput.into());
            }
        }
        #[cfg(unix)]
        if create {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o077 != 0 {
                fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
            }
        }
    }
    Ok(profile)
}

fn write_profile(data: &Path, account: &Account) -> io::Result<()> {
    let profile = profile(data, &account.id, true)?;
    write_cli_profile_token(&profile, account)
}

pub(crate) fn prepare(data: &Path, prepared: &Account) -> Result<(), String> {
    // Serialize publication with recycle-bin cleanup. Never resurrect a token
    // if this account was removed or re-imported during the async refresh.
    let _lock = super::lock_account_index()?;
    let latest = super::load_account(&prepared.id)?;
    if latest.storage_generation != prepared.storage_generation || latest.id != prepared.id {
        return Err(PROFILE_ERROR.into());
    }
    latest.require_saved_login()?;
    write_profile(data, &latest).map_err(|_| PROFILE_ERROR.to_owned())
}

pub(super) fn remove_token(data: &Path, id: &str) -> io::Result<()> {
    let dir = match profile(data, id, false) {
        Ok(dir) => dir,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for name in [CLI_TOKEN_FILE, CLI_UNIFIED_TOKEN_FILE, CLI_UNIFIED_SESSION_FILE] {
        match fs::remove_file(dir.join(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TokenData;

    fn account(id: &str) -> Account {
        Account::new(
            id.into(),
            format!("{id}@example.invalid"),
            TokenData::new(
                format!("access-{id}"),
                "refresh".into(),
                3600,
                None,
                None,
                None,
            ),
        )
    }

    #[test]
    fn profiles_are_private_stable_and_leave_shared_sign_in_alone() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let shared = data.join(".gemini/antigravity-cli");
        fs::create_dir_all(&shared).unwrap();
        fs::write(shared.join(CLI_TOKEN_FILE), "shared").unwrap();
        let mut a = account("a");
        let b = account("b");
        write_profile(data, &a).unwrap();
        write_profile(data, &b).unwrap();
        let first = profile(data, &a.id, false).unwrap();
        let second = profile(data, &b.id, false).unwrap();
        let read = |dir: &Path| -> serde_json::Value {
            serde_json::from_slice(&fs::read(dir.join(CLI_TOKEN_FILE)).unwrap()).unwrap()
        };
        assert_ne!(first, second);
        assert_eq!(first, home(data, "a").join(".gemini/antigravity-cli"));
        assert_eq!(read(&first)["id_token_email"], a.email);
        assert_eq!(read(&second)["id_token_email"], b.email);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for path in [home(data, "a"), first.join(CLI_TOKEN_FILE)] {
                assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o077, 0);
            }
        }
        fs::write(first.join("history"), "keep").unwrap();
        a.token.access_token = "renewed".into();
        write_profile(data, &a).unwrap();
        assert_eq!(read(&first)["token"]["access_token"], "renewed");
        remove_token(data, "a").unwrap();
        remove_token(data, "a").unwrap();
        assert!(!first.join(CLI_TOKEN_FILE).exists());
        assert!(first.join("history").exists());
        assert_eq!(read(&second)["token"]["access_token"], "access-b");
        assert_eq!(
            fs::read_to_string(shared.join(CLI_TOKEN_FILE)).unwrap(),
            "shared"
        );
    }

    #[cfg(unix)]
    #[test]
    fn links_cannot_redirect_write_or_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let shared = data.join(".gemini/antigravity-cli");
        fs::create_dir_all(&shared).unwrap();
        fs::write(shared.join(CLI_TOKEN_FILE), "shared").unwrap();
        fs::create_dir_all(home(data, "a")).unwrap();
        std::os::unix::fs::symlink(data.join(".gemini"), home(data, "a").join(".gemini")).unwrap();
        assert!(write_profile(data, &account("a")).is_err());
        assert!(remove_token(data, "a").is_err());
        assert_eq!(
            fs::read_to_string(shared.join(CLI_TOKEN_FILE)).unwrap(),
            "shared"
        );
    }
}
