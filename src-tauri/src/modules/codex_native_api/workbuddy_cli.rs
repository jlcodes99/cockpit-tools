//! A single, explicit login owned by the official CodeBuddy Code CLI.
//! The preview has no fallback to a desktop token, including on setup failure.
//! No changes to the shared account pool or the user's regular CLI settings.
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use super::contract::ServiceError;
use crate::models::codex_local_access::{CodexLocalAccessCollection, WorkbuddyCliStatus};
use serde::Deserialize;

#[path = "workbuddy_cli_identity.rs"]
pub(super) mod identity;

pub(super) const GENERATION_PREFIX: &str = "wbcli1:";
const PREFIX: &str = "workbuddy-oauth:";
// This preview targets the exact CLI contract verified for identity and
// delegated tools. Other builds still discover their bundled CLI as usual.
const VERIFIED_VERSION: &str = "2.192.0";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Config {
    member_id: String,
    node_path: PathBuf,
    package_dir: PathBuf,
    profile_home: PathBuf,
}

#[derive(Deserialize)]
struct Manifest {
    name: String,
    version: String,
}

struct Installation {
    config: Config,
    version: String,
}

/// The only account datum sent across the selection/launch boundary is a
/// comparison identity, never a login secret. Do not serialize or log this.
pub(crate) struct Binding {
    pub(crate) member_id: String,
    pub(crate) generation: String,
    pub(super) node: PathBuf,
    pub(super) entry: PathBuf,
    pub(super) home: PathBuf,
    subject: String,
}

#[derive(Clone, Copy)]
enum Setup {
    Invalid,
    MissingCli,
    MissingProfile,
    MissingAccount,
}

impl Setup {
    fn label(self) -> &'static str {
        match self {
            Self::Invalid => "invalid_config",
            Self::MissingCli => "cli_unavailable",
            Self::MissingProfile => "profile_unavailable",
            Self::MissingAccount => "account_unavailable",
        }
    }

    fn error(self) -> ServiceError {
        let (code, detail) = match self {
            Self::Invalid => ("workbuddy_cli_config_invalid", "The WorkBuddy CLI preview requires a valid workbuddy-cli.json next to the application. Restart after correcting it."),
            Self::MissingCli => ("workbuddy_standalone_cli_missing", "This preview requires CodeBuddy Code CLI 2.192.0 and Node. Check the configured installation and restart."),
            Self::MissingProfile => ("workbuddy_cli_profile_missing", "The configured CodeBuddy Code login directory is unavailable. Restore the profile and restart."),
            Self::MissingAccount => ("workbuddy_cli_account_unavailable", "The bound WorkBuddy personal account is unavailable in Cockpit. Check the account and member settings."),
        };
        ServiceError::new(503, code, detail).with_upstream_not_sent(true)
    }
}

fn parse_config(data: &[u8]) -> Result<Config, Setup> {
    let cfg: Config = serde_json::from_slice(data).map_err(|_| Setup::Invalid)?;
    let member = cfg.member_id.strip_prefix(PREFIX).ok_or(Setup::Invalid)?;
    if member.is_empty()
        || member.len() > 180
        || member.contains("..")
        || !member
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        || !cfg.node_path.is_absolute()
        || !cfg.package_dir.is_absolute()
        || !cfg.profile_home.is_absolute()
    {
        return Err(Setup::Invalid);
    }
    Ok(cfg)
}

fn read_installation(file: &Path) -> Result<Installation, Setup> {
    let config = parse_config(&std::fs::read(file).map_err(|_| Setup::Invalid)?)?;
    let version = check_package(&config.package_dir)?;
    if !config.node_path.is_file() {
        return Err(Setup::MissingCli);
    }
    if !config.profile_home.join(".codebuddy").is_dir() {
        return Err(Setup::MissingProfile);
    }
    Ok(Installation { config, version })
}

fn check_package(directory: &Path) -> Result<String, Setup> {
    let manifest: Manifest = serde_json::from_slice(
        &std::fs::read(directory.join("package.json")).map_err(|_| Setup::MissingCli)?,
    )
    .map_err(|_| Setup::MissingCli)?;
    if manifest.name != "@tencent-ai/codebuddy-code"
        || manifest.version != VERIFIED_VERSION
        || !directory.join("bin/codebuddy").is_file()
    {
        return Err(Setup::MissingCli);
    }
    Ok(manifest.version)
}

fn install_path() -> Option<Result<PathBuf, Setup>> {
    #[cfg(test)]
    {
        // A test binary must never pick up a real profile by accident.
        if std::env::var("COCKPIT_WB_CLI_LIVE").as_deref() != Ok("1") {
            return None;
        }
        Some(
            std::env::var_os("COCKPIT_WB_CLI_TEST_CONFIG")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .ok_or(Setup::Invalid),
        )
    }
    #[cfg(not(test))]
    {
        cfg!(feature = "workbuddy-cli-preview").then(|| {
            std::env::current_exe()
                .map(|file| file.with_file_name("workbuddy-cli.json"))
                .map_err(|_| Setup::Invalid)
        })
    }
}

fn installation() -> Option<Result<&'static Installation, Setup>> {
    static SETUP: OnceLock<Option<Result<Installation, Setup>>> = OnceLock::new();
    SETUP
        .get_or_init(|| install_path().map(|path| path.and_then(|p| read_installation(&p))))
        .as_ref()
        .map(|r| r.as_ref().map_err(|e| *e))
}

pub(crate) fn eligible_member(member: &str) -> bool {
    match installation() {
        None => true,
        Some(Ok(cli)) => member == cli.config.member_id,
        Some(Err(_)) => false,
    }
}

pub(super) fn separate_sessions() -> bool {
    installation().is_some()
}

pub(super) fn check_launch(binding: &Binding) -> Result<(), ServiceError> {
    let Some(setup) = installation() else {
        #[cfg(test)]
        if binding.generation == "wbcli1:test" {
            return Ok(());
        }
        return Err(Setup::Invalid.error());
    };
    let config = &setup.map_err(Setup::error)?.config;
    if binding.member_id != config.member_id
        || binding.home != config.profile_home
        || binding.entry != config.package_dir.join("bin/codebuddy")
        || binding.node != config.node_path
    {
        return Err(source_changed());
    }
    check_package(&config.package_dir).map_err(Setup::error)?;
    Ok(())
}

impl Installation {
    fn bind(&self) -> Result<Arc<Binding>, Setup> {
        let config = &self.config;
        let id = config
            .member_id
            .strip_prefix(PREFIX)
            .ok_or(Setup::Invalid)?;
        let subject = crate::modules::workbuddy_account::cli_personal_subject(id)
            .ok_or(Setup::MissingAccount)?;
        let entry = config.package_dir.join("bin/codebuddy");
        if !config.node_path.is_file()
            || !entry.is_file()
            || check_package(&config.package_dir).is_err()
        {
            return Err(Setup::MissingCli);
        }
        if !config.profile_home.join(".codebuddy").is_dir() {
            return Err(Setup::MissingProfile);
        }
        // A checkpoint must be tied to its account *and* CLI profile. Do not
        // embed the local path or user identifier in the persisted scope.
        let scope = serde_json::json!([config.member_id, subject, config.profile_home]);
        let generation = format!(
            "{GENERATION_PREFIX}{}",
            crate::modules::codex_local_access::workbuddy_delegate_hash(&scope.to_string())
        );
        Ok(Arc::new(Binding {
            member_id: config.member_id.clone(),
            generation,
            node: config.node_path.clone(),
            entry,
            home: config.profile_home.clone(),
            subject,
        }))
    }
}

pub(crate) fn binding() -> Result<Option<Arc<Binding>>, ServiceError> {
    installation()
        .map(|i| i.and_then(Installation::bind).map_err(Setup::error))
        .transpose()
}

pub(crate) fn status(
    collection: Option<&CodexLocalAccessCollection>,
) -> Option<WorkbuddyCliStatus> {
    let setup = installation()?;
    let member_id = setup.ok().map(|i| i.config.member_id.clone());
    let in_pool = member_id.as_ref().is_some_and(|id| {
        collection.is_some_and(|c| c.account_ids.contains(id) && !c.paused_account_ids.contains(id))
    });
    Some(WorkbuddyCliStatus {
        member_id,
        in_pool,
        version: setup.ok().map(|i| i.version.clone()),
        setup_error: setup.and_then(Installation::bind).err().map(Setup::label),
    })
}

pub(super) fn crossing(old: &str, next: &str) -> bool {
    old != next && (old.starts_with(GENERATION_PREFIX) || next.starts_with(GENERATION_PREFIX))
}

pub(super) fn source_changed() -> ServiceError {
    ServiceError::new(409, "workbuddy_cli_source_changed",
        "The previous conversation belongs to a different WorkBuddy login source. Start a new conversation.").with_upstream_not_sent(true)
}

#[cfg(test)]
impl Binding {
    pub(crate) fn fixture(member_id: &str) -> Arc<Self> {
        Arc::new(Self {
            member_id: member_id.into(),
            generation: "wbcli1:test".into(),
            node: PathBuf::new(),
            entry: PathBuf::new(),
            home: PathBuf::new(),
            subject: "test-member".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_configuration_is_opt_in_and_fail_closed() {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("workbuddy-cli.json");
        assert!(matches!(read_installation(&config), Err(Setup::Invalid)));
        let mut data = serde_json::json!({"memberId":"workbuddy-oauth:a","nodePath":tmp.path().join("node"),"packageDir":tmp.path(),"profileHome":tmp.path()});
        assert!(parse_config(&serde_json::to_vec(&data).unwrap()).is_ok());
        for bad in [
            "workbuddy-oauth:",
            "workbuddy-oauth:../a",
            "antigravity-oauth:a",
            "a",
        ] {
            data["memberId"] = serde_json::json!(bad);
            assert!(parse_config(&serde_json::to_vec(&data).unwrap()).is_err());
        }
        data["memberId"] = serde_json::json!("workbuddy-oauth:a");
        data["nodePath"] = serde_json::json!("node");
        assert!(parse_config(&serde_json::to_vec(&data).unwrap()).is_err());
        data["nodePath"] = serde_json::json!(tmp.path().join("node"));
        std::fs::write(&config, serde_json::to_vec(&data).unwrap()).unwrap();
        assert!(matches!(read_installation(&config), Err(Setup::MissingCli)));
        std::fs::write(tmp.path().join("node"), "fixture").unwrap();
        std::fs::create_dir(tmp.path().join("bin")).unwrap();
        std::fs::write(tmp.path().join("bin/codebuddy"), "fixture").unwrap();
        std::fs::write(
            tmp.path().join("package.json"),
            r#"{"name":"@tencent-ai/codebuddy-code","version":"2.192.0"}"#,
        )
        .unwrap();
        assert!(matches!(
            read_installation(&config),
            Err(Setup::MissingProfile)
        ));
        std::fs::create_dir(tmp.path().join(".codebuddy")).unwrap();
        assert!(read_installation(&config).is_ok());
        std::fs::write(
            tmp.path().join("package.json"),
            r#"{"name":"@tencent-ai/codebuddy-code","version":"2.185.0"}"#,
        )
        .unwrap();
        assert!(matches!(read_installation(&config), Err(Setup::MissingCli)));
    }

    #[test]
    fn standalone_sessions_never_cross_login_sources() {
        for old in ["", "wb2:old", "wbcli1:different", "ag:account"] {
            assert!(crossing(old, "wbcli1:test"));
            assert!(crossing("wbcli1:test", old));
        }
        assert!(!crossing("wbcli1:test", "wbcli1:test"));
        assert!(!crossing("wb2:a", "wb2:b"));
    }
}
