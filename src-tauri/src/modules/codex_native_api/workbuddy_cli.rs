//! Each personal account is bound to a distinct official CodeBuddy Code login.
//! Configured CLI accounts never fall back to a desktop token.
//! No changes to the shared account pool or the user's regular CLI settings.
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock, RwLock},
};

use super::contract::ServiceError;
use crate::models::codex_local_access::{
    CodexLocalAccessCollection, WorkbuddyCliMemberStatus, WorkbuddyCliStatus,
};
#[path = "workbuddy_cli_health.rs"]
mod health;
use health::Activity;
#[path = "workbuddy_cli_credits.rs"]
pub(crate) mod credits;
use serde::{Deserialize, Serialize};

#[path = "codebuddy_cli_accounts.rs"]
pub(crate) mod accounts;

#[path = "workbuddy_cli_identity.rs"]
pub(super) mod identity;

pub(super) const GENERATION_PREFIX: &str = "wbcli1:";
const PREFIX: &str = "workbuddy-oauth:";
// This preview targets the exact CLI contract verified for identity and
// delegated tools. Other builds still discover their bundled CLI as usual.
const VERIFIED_VERSION: &str = "2.192.0";

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Config {
    node_path: PathBuf,
    package_dir: PathBuf,
    profiles: Vec<Profile>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Profile {
    member_id: String,
    profile_home: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    personal: Option<accounts::PersonalLogin>,
    #[serde(default, skip_serializing_if = "accounts::Details::is_empty")]
    details: accounts::Details,
    #[serde(skip)]
    activity: Arc<Activity>,
    #[serde(skip)]
    credits: Arc<credits::CreditState>,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields, rename_all_fields = "camelCase")]
enum ConfigFile {
    Pool(Config),
    Single {
        node_path: PathBuf,
        package_dir: PathBuf,
        member_id: String,
        profile_home: PathBuf,
    },
}

#[derive(Deserialize)]
struct Manifest {
    name: String,
    version: String,
}

struct Installation {
    config: Config,
    profile_by_member: std::collections::HashMap<String, usize>,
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
    pub(super) subject: String,
    pub(crate) activity: Arc<Activity>,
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
            Self::Invalid => ("workbuddy_cli_config_invalid", "The CodeBuddy CLI login configuration could not be read."),
            Self::MissingCli => ("workbuddy_standalone_cli_missing", "CodeBuddy Code CLI 2.192.0 and Node are required. Check the local installation."),
            Self::MissingProfile => ("workbuddy_cli_profile_missing", "The CodeBuddy CLI login directory is unavailable. Sign in to CodeBuddy CLI again."),
            Self::MissingAccount => ("workbuddy_cli_account_unavailable", "The bound WorkBuddy personal account is unavailable in Cockpit. Check the account and member settings."),
        };
        ServiceError::new(503, code, detail).with_upstream_not_sent(true)
    }
}

fn profile_key(path: &Path) -> PathBuf {
    // Compare physical names too: a junction must not turn two slots into
    // a shared login. Preserve the original path for old checkpoint scopes.
    let normalized = path
        .canonicalize()
        .unwrap_or_else(|_| path.components().collect());
    #[cfg(windows)]
    let normalized = PathBuf::from(normalized.to_string_lossy().to_lowercase());
    normalized
}

fn parse_config(data: &[u8]) -> Result<Config, Setup> {
    let config = match serde_json::from_slice(data).map_err(|_| Setup::Invalid)? {
        ConfigFile::Pool(config) => config,
        ConfigFile::Single {
            node_path,
            package_dir,
            member_id,
            profile_home,
        } => Config {
            node_path,
            package_dir,
            profiles: vec![Profile {
                member_id,
                profile_home,
                personal: None,
                details: Default::default(),
                activity: Default::default(),
                credits: Default::default(),
            }],
        },
    };
    if !config.node_path.is_absolute()
        || !config.package_dir.is_absolute()
        || config.profiles.is_empty()
        || config.profiles.iter().filter(|p| p.active()).count() > 32
    {
        return Err(Setup::Invalid);
    }
    let mut identities = std::collections::HashSet::new();
    let mut ids = std::collections::HashSet::new();
    let mut paths = std::collections::HashSet::new();
    for p in &config.profiles {
        let id = p.member_id.strip_prefix(PREFIX).ok_or(Setup::Invalid)?;
        if p.personal.as_ref().is_some_and(|a| {
            a.subject.trim().is_empty() || a.name.trim().is_empty()
                || !identities.insert(a.subject.trim().to_lowercase())
        }) || id.is_empty()
            || id.len() > 180
            || id.contains("..")
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
            || !ids.insert(id.to_ascii_lowercase())
            || !p.profile_home.is_absolute()
            || p.profile_home
                .components()
                .any(|part| part == std::path::Component::ParentDir)
            || !paths.insert(profile_key(&p.profile_home))
            || !paths.insert(profile_key(&p.profile_home.join(".codebuddy")))
        {
            return Err(Setup::Invalid);
        }
    }
    Ok(config)
}

fn read_installation(file: &Path) -> Result<Installation, Setup> {
    let config = parse_config(&std::fs::read(file).map_err(|_| Setup::Invalid)?)?;
    prepare_installation(config)
}

fn prepare_installation(config: Config) -> Result<Installation, Setup> {
    let version = check_package(&config.package_dir)?;
    if !config.node_path.is_file() {
        return Err(Setup::MissingCli);
    }
    // A not-yet-signed-in second account must not prevent the first from
    // serving. Check each login directory again when granting that account.
    if config.profiles.len() == 1
        && config.profiles[0].personal.is_none()
        && !config.profiles[0].profile_home.join(".codebuddy").is_dir()
    {
        return Err(Setup::MissingProfile);
    }
    let profile_by_member = config
        .profiles
        .iter()
        .enumerate()
        .filter(|(_, profile)| profile.active())
        .map(|(index, profile)| (profile.member_id.clone(), index))
        .collect();
    Ok(Installation {
        config,
        profile_by_member,
        version,
    })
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
        let root = match crate::modules::account::get_data_dir() {
            Ok(root) => root,
            Err(_) => return Some(Err(Setup::Invalid)),
        };
        let managed = root.join(accounts::INDEX);
        match managed.try_exists() {
            Ok(true) => return Some(Ok(managed)),
            Err(_) => return Some(Err(Setup::Invalid)),
            Ok(false) => (),
        }
        cfg!(feature = "workbuddy-cli-preview").then(|| {
            let portable = std::env::current_exe()
                .map_err(|_| Setup::Invalid)?.with_file_name("workbuddy-cli.json");
            if portable.try_exists().map_err(|_| Setup::Invalid)? {
                return Ok(portable);
            }
            Ok(root.join("workbuddy-cli.json"))
        })
    }
}

type CurrentInstallation = Option<Result<Arc<Installation>, Setup>>;

fn registry() -> &'static RwLock<CurrentInstallation> {
    static SETUP: OnceLock<RwLock<CurrentInstallation>> = OnceLock::new();
    SETUP.get_or_init(|| {
        let current = install_path().map(|path| path.and_then(|p| read_installation(&p)).map(Arc::new));
        RwLock::new(current)
    })
}

fn installation() -> CurrentInstallation {
    registry().read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn member_error() -> ServiceError {
    ServiceError::new(
        403,
        "workbuddy_cli_member_mismatch",
        "This member has no independent CLI profile. Check the account binding.",
    )
    .with_upstream_not_sent(true)
}

// A blocked peer must not turn an unrelated account's admission wait into
// a credential failure. Global installation or caller errors still propagate.
pub(super) fn member_unavailable(code: &str) -> bool {
    matches!(
        code,
        "workbuddy_cli_login_required"
            | "workbuddy_cli_identity_mismatch"
            | "workbuddy_cli_identity_unverified"
            | "workbuddy_cli_member_cooldown"
            | "workbuddy_cli_profile_missing"
            | "workbuddy_cli_account_unavailable"
    )
}

pub(crate) fn eligible_member(member: &str) -> bool {
    #[cfg(test)]
    if let Ok(eligible) = TEST_PROFILES.try_with(|profiles| profiles.iter().any(|p| p.member_id == member)) {
        return eligible;
    }
    installation().is_some_and(|cli| cli.is_ok_and(|i| i.profile(member).is_some()))
}

pub(crate) fn configured() -> Result<bool, ServiceError> {
    match installation() {
        None => Ok(false),
        Some(Ok(_)) => Ok(true),
        Some(Err(error)) => Err(error.error()),
    }
}

pub(super) fn separate_sessions() -> bool {
    installation().is_some()
}

pub(super) fn check_launch(binding: &Binding) -> Result<(), ServiceError> {
    let Some(setup) = installation() else {
        #[cfg(test)]
        if binding.generation.starts_with("wbcli1:test:") {
            return Ok(());
        }
        return Err(Setup::Invalid.error());
    };
    let cli = setup.map_err(Setup::error)?;
    let profile = cli.profile(&binding.member_id).ok_or_else(member_error)?;
    if binding.home != profile.profile_home
        || binding.entry != cli.config.package_dir.join("bin/codebuddy")
        || binding.node != cli.config.node_path
    {
        return Err(source_changed());
    }
    cli.check_home(profile).map_err(Setup::error)?;
    check_package(&cli.config.package_dir).map_err(Setup::error)?;
    Ok(())
}

impl Profile {
    fn active(&self) -> bool {
        self.details.recycled.is_none()
    }

    fn summary(&self) -> Option<crate::modules::workbuddy_account::CliPersonalSummary> {
        let id = self.member_id.strip_prefix(PREFIX)?;
        if let Some(personal) = &self.personal {
            return Some(crate::modules::workbuddy_account::CliPersonalSummary {
                subject: personal.subject.clone(),
                email: personal.name.clone(),
                plan_type: personal.plan_type.clone(),
            });
        }
        crate::modules::workbuddy_account::cli_personal_summary(id)
    }

    fn generation(&self, subject: &str) -> String {
        let scope = serde_json::json!([self.member_id, subject, self.profile_home]);
        format!(
            "{GENERATION_PREFIX}{}",
            crate::modules::codex_local_access::workbuddy_delegate_hash(&scope.to_string())
        )
    }
}

impl Installation {
    fn profile(&self, member: &str) -> Option<&Profile> {
        self.config
            .profiles
            .get(*self.profile_by_member.get(member)?)
    }

    fn check_home(&self, profile: &Profile) -> Result<(), Setup> {
        let store = profile.profile_home.join(".codebuddy");
        if !store.is_dir() {
            return Err(Setup::MissingProfile);
        }
        // A missing profile can be created after startup. Refuse aliases
        // introduced since parsing, without disabling unrelated members.
        let login = profile_key(&store);
        if self.config.profiles.iter().any(|other| {
            other.member_id != profile.member_id
                && profile_key(&other.profile_home.join(".codebuddy")) == login
        }) {
            return Err(Setup::Invalid);
        }
        Ok(())
    }

    fn bind(&self, profile: &Profile) -> Result<Arc<Binding>, Setup> {
        self.check_home(profile)?;
        let subject = profile.summary().ok_or(Setup::MissingAccount)?.subject;
        let entry = self.config.package_dir.join("bin/codebuddy");
        if !self.config.node_path.is_file() || check_package(&self.config.package_dir).is_err() {
            return Err(Setup::MissingCli);
        }
        let generation = profile.generation(&subject);
        Ok(Arc::new(Binding {
            member_id: profile.member_id.clone(),
            generation,
            node: self.config.node_path.clone(),
            entry,
            home: profile.profile_home.clone(),
            subject,
            activity: profile.activity.clone(),
        }))
    }
}

// A catalog probe is the explicit way to recheck a repaired login. It still
// verifies the same subject before the CLI is asked for any model metadata.
pub(crate) fn catalog_binding(member: &str) -> Result<Option<Arc<Binding>>, ServiceError> {
    #[cfg(test)]
    if let Ok(fixture) =
        TEST_PROFILES.try_with(|profiles| profiles.iter().find(|p| p.member_id == member).cloned())
    {
        return fixture.map(Some).ok_or_else(member_error);
    }
    let Some(setup) = installation() else {
        return Ok(None);
    };
    let cli = setup.map_err(Setup::error)?;
    let Some(profile) = cli.profile(member) else { return Ok(None) };
    cli.bind(profile).map(Some).map_err(Setup::error)
}

pub(crate) fn binding_for(member: &str) -> Result<Option<Arc<Binding>>, ServiceError> {
    let binding = catalog_binding(member)?;
    if let Some(cli) = &binding {
        cli.activity.check()?;
    }
    Ok(binding)
}

// The T3 launcher needs the executable and isolated home, but neither a
// desktop credential nor the personal UID belongs in T3's provider files.
pub(crate) fn t3_profile(id: &str) -> Result<Option<serde_json::Value>, String> {
    use sha2::{Digest, Sha256};
    let member = format!("{PREFIX}{id}");
    let Some(setup) = installation() else { return Ok(None) };
    let cli = setup.map_err(|e| e.error().code.to_string())?;
    let Some(profile) = cli.profile(&member) else { return Ok(None) };
    let binding = cli.bind(profile).map_err(|e| e.error().code.to_string())?;
    Ok(Some(serde_json::json!({
        "source": "official-cli", "domestic": true, "accountId": id,
        "node": binding.node, "entry": binding.entry, "home": binding.home,
        "version": VERIFIED_VERSION,
        "subjectHash": format!("{:x}", Sha256::digest(binding.subject.trim().to_lowercase().as_bytes())),
    })))
}

pub(crate) fn load(member: &str) -> Option<usize> {
    #[cfg(test)]
    if let Ok(load) = TEST_PROFILES.try_with(|profiles| {
        profiles
            .iter()
            .find(|p| p.member_id == member)
            .map(|p| p.activity.running())
    }) {
        return load;
    }
    let cli = installation()?.ok()?;
    let slot = cli.profile(member)?;
    Some(slot.activity.running())
}

pub(crate) fn status(
    collection: Option<&CodexLocalAccessCollection>,
) -> Option<WorkbuddyCliStatus> {
    let setup = installation()?;
    let mut members = Vec::new();
    if let Ok(cli) = &setup {
        for profile in cli.config.profiles.iter().filter(|p| p.active()) {
            let id = &profile.member_id;
            let in_pool = collection
                .is_some_and(|c| c.account_ids.contains(id) && !c.paused_account_ids.contains(id));
            let setup_error = cli
                .bind(profile)
                .err()
                .map(Setup::label)
                .or_else(|| profile.activity.current().map(|s| s.label()));
            members.push(WorkbuddyCliMemberStatus {
                member_id: id.clone(),
                in_pool,
                setup_error,
                credits: profile
                    .credits
                    .view(profile, chrono::Utc::now().timestamp_millis()),
            });
        }
    }
    let single = members.first().filter(|_| members.len() == 1);
    Some(WorkbuddyCliStatus {
        member_id: single.map(|s| s.member_id.clone()),
        in_pool: members.iter().any(|m| m.in_pool),
        version: setup.as_ref().ok().map(|i| i.version.clone()),
        setup_error: setup
            .err()
            .map(Setup::label)
            .or_else(|| single.and_then(|s| s.setup_error)),
        members,
    })
}

#[cfg(test)]
tokio::task_local! {
    pub(crate) static TEST_PROFILES: Vec<Arc<Binding>>;
}

#[cfg(test)]
pub(crate) fn test_profiles() -> Result<Vec<Arc<Binding>>, ServiceError> {
    let cli = installation()
        .ok_or_else(member_error)?
        .map_err(Setup::error)?;
    cli.config
        .profiles
        .iter()
        .filter(|p| p.active())
        .map(|p| cli.bind(p).map_err(Setup::error))
        .collect()
}

#[cfg(test)]
pub(crate) fn binding() -> Result<Option<Arc<Binding>>, ServiceError> {
    if installation().is_none() {
        return Ok(None);
    }
    let profiles = test_profiles()?;
    if profiles.len() != 1 {
        return Err(member_error());
    }
    Ok(profiles.into_iter().next())
}

pub(super) fn crossing(old: &str, next: &str) -> bool {
    old != next && (old.starts_with(GENERATION_PREFIX) || next.starts_with(GENERATION_PREFIX))
}

// The generation is persisted in checkpoints, but the actual login used by a
// live actor or a new grant is determined by its binding. Check both, even
// when the member ID is unchanged. Desktop token rotations need no CLI match.
pub(super) fn verify_source(
    generation: &str,
    binding: Option<&Binding>,
) -> Result<(), ServiceError> {
    let matches = match binding {
        Some(cli) => generation.starts_with(GENERATION_PREFIX) && cli.generation == generation,
        None => !generation.starts_with(GENERATION_PREFIX),
    };
    if matches {
        Ok(())
    } else {
        Err(source_changed())
    }
}

pub(super) fn source_changed() -> ServiceError {
    ServiceError::new(409, "workbuddy_cli_source_changed",
        "The previous conversation belongs to a different WorkBuddy login source. Start a new conversation.").with_upstream_not_sent(true)
}

#[cfg(test)]
impl Binding {
    pub(crate) fn fixture(member_id: &str) -> Arc<Self> {
        Self::fixture_with_subject(member_id, "test-member")
    }

    pub(crate) fn fixture_with_subject(member_id: &str, subject: &str) -> Arc<Self> {
        Arc::new(Self {
            member_id: member_id.into(),
            generation: format!("wbcli1:test:{member_id}"),
            activity: Default::default(),
            node: PathBuf::new(),
            entry: PathBuf::new(),
            home: PathBuf::new(),
            subject: subject.into(),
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
    fn standalone_pool_rejects_duplicate_slots_and_preserves_valid_siblings() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let first = root.join("one");
        let second = root.join("two");
        std::fs::create_dir_all(first.join(".codebuddy")).unwrap();
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("node"), "fixture").unwrap();
        std::fs::write(root.join("bin/codebuddy"), "fixture").unwrap();
        std::fs::write(
            root.join("package.json"),
            r#"{"name":"@tencent-ai/codebuddy-code","version":"2.192.0"}"#,
        )
        .unwrap();
        let mut doc = serde_json::json!({
            "nodePath":root.join("node"), "packageDir":root,
            "profiles":[{"memberId":"workbuddy-oauth:one","profileHome":first},
                {"memberId":"workbuddy-oauth:two","profileHome":second}]
        });
        let file = root.join("profiles.json");
        std::fs::write(&file, doc.to_string()).unwrap();
        let cli = read_installation(&file).ok().unwrap();
        assert_eq!(
            cli.profile("workbuddy-oauth:two").unwrap().profile_home,
            second
        );
        assert_eq!(
            cli.profile("workbuddy-oauth:one").unwrap().profile_home,
            first
        );
        assert!(cli.check_home(&cli.config.profiles[0]).is_ok());
        assert!(matches!(
            cli.check_home(&cli.config.profiles[1]),
            Err(Setup::MissingProfile)
        ));
        assert!(cli.profile("workbuddy-oauth:three").is_none());
        std::fs::create_dir_all(second.join(".codebuddy")).unwrap();
        assert!(cli.check_home(&cli.config.profiles[1]).is_ok());
        let invalid =
            |d: &serde_json::Value| assert!(parse_config(d.to_string().as_bytes()).is_err());
        doc["memberId"] = serde_json::json!("workbuddy-oauth:one");
        invalid(&doc);
        doc.as_object_mut().unwrap().remove("memberId");
        doc["profiles"][1]["profileHome"] = serde_json::json!(first.join("."));
        invalid(&doc);
        doc["profiles"][1]["profileHome"] = serde_json::json!(second);
        doc["profiles"][1]["memberId"] = serde_json::json!("workbuddy-oauth:ONE");
        invalid(&doc);
        doc["profiles"] = serde_json::json!([]);
        invalid(&doc);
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
