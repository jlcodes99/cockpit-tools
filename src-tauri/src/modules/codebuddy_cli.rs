use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::models::codebuddy::CodebuddyAccount;
use crate::modules::codex_native_api::workbuddy_cli::accounts as personal;
use crate::modules::codebuddy_cli_sessions as sessions;
use crate::modules::{account, atomic_write, secure_account_storage};

pub(crate) const RUN_ARG: &str = "--cockpit-codebuddy-cli";
pub(crate) const FOLLOW_POINTER_ARG: &str = "--follow-pointer";
pub(crate) const FOLLOW_FALLTHROUGH_EXIT_CODE: i32 = 125;
pub(super) const INSTANCES_FILE: &str = "codebuddy_cli_instances.json";
const WORKING_DIR_FILE: &str = "working-dir.json";

#[cfg(test)]
#[path = "codebuddy_cli_selection_tests.rs"]
mod selection_tests;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Region {
    International,
    China,
}

impl Region {
    pub(super) fn account_dir(self) -> &'static str {
        match self {
            Self::International => "codebuddy_accounts",
            Self::China => "codebuddy_cn_accounts",
        }
    }
}

/// 把刚选中的账号写成本机 cbc 的默认登录态。
///
/// cbc 的登录态路径由官方 `getBasePath()` 固定，不受 `CODEBUDDY_CONFIG_DIR` 影响；
/// 裸 `codebuddy`、带参回落、直接运行原生程序以及 Orca 的 `codebuddy --acp` 都读它。
/// 只有 Cockpit 自己的终端跟随 / CLI profile 启动会额外传 `CODEBUDDY_AUTH_TOKEN`。
/// 因此每次显式切号同步这一份文件，才能让所有入口默认使用同一账号与地区。
///
/// 写入沿用 merge 语义并保留 cbc 私有字段；遇到无法解析的既有文件会拒绝覆盖
/// （宁可让切号带警告，也不破坏用户未知的登录数据）。
// The lock covers both eligibility and IO. Remember the last attempted selection
// even if pointer publication fails, so an old on-disk pointer cannot authorize
// an old account's refresh after a failed switch in this process.
#[derive(Default)]
struct DefaultCliSelection(std::sync::Mutex<Option<AccountRef>>);

impl DefaultCliSelection {
    fn select(
        &self,
        selected: AccountRef,
        publish: impl FnOnce() -> Result<(), String>,
        write: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let mut current = self.0.lock().map_err(|_| "CLI selection lock poisoned")?;
        *current = Some(selected);
        publish()?;
        write()
    }

    fn refresh(
        &self,
        selected: &AccountRef,
        points_to: impl FnOnce() -> bool,
        write: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let current = self.0.lock().map_err(|_| "CLI selection lock poisoned")?;
        if current.as_ref().is_none_or(|current| current == selected) && points_to() {
            write()?;
        }
        Ok(())
    }
}

static DEFAULT_AUTH_SELECTION: DefaultCliSelection = DefaultCliSelection(std::sync::Mutex::new(None));

pub(crate) fn select_default_cli_account(
    account: &CodebuddyAccount,
    region: Region,
) -> Result<(), String> {
    DEFAULT_AUTH_SELECTION.select(
        AccountRef { region, account_id: account.id.clone() },
        || {
            let dir = crate::modules::account::get_data_dir()?;
            crate::modules::codebuddy_terminal_follow::publish_current_account(
                &dir, region, Some(&account.id),
            )
        },
        || sync_default_cli_auth(account, region),
    )
}

pub(crate) fn refresh_selected_cli_account(
    account: &CodebuddyAccount,
    region: Region,
) -> Result<(), String> {
    DEFAULT_AUTH_SELECTION.refresh(
        &AccountRef { region, account_id: account.id.clone() },
        || crate::modules::codebuddy_terminal_follow::pointer_points_to(region, &account.id),
        || sync_default_cli_auth(account, region),
    )
}

fn sync_default_cli_auth(
    account: &CodebuddyAccount,
    region: Region,
) -> Result<(), String> {
    let default_domain = match region {
        Region::International => crate::modules::codebuddy_cli_auth::DEFAULT_DOMAIN_INTERNATIONAL,
        Region::China => crate::modules::codebuddy_cli_auth::DEFAULT_DOMAIN_CN,
    };
    let mut last_error = String::new();
    for attempt in 0..2 {
        match crate::modules::codebuddy_cli_auth::write_account_to_cli_auth_file_with_default_domain(
            account,
            default_domain,
        ) {
            Ok(_) => {
                crate::modules::logger::log_info(&format!(
                    "[CodeBuddy CLI] 默认登录态已同步: region={region:?}"
                ));
                return Ok(());
            }
            Err(error) => {
                last_error = error;
                if attempt == 0 {
                    crate::modules::logger::log_warn(
                        "[CodeBuddy CLI] 默认登录态同步失败，重试一次",
                    );
                }
            }
        }
    }
    Err(last_error)
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccountRef {
    pub region: Region,
    pub account_id: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Instance {
    pub id: uuid::Uuid,
    pub name: String,
    pub account: LaunchAccount,
    pub working_dir: PathBuf,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstanceDraft {
    pub id: Option<uuid::Uuid>,
    pub name: String,
    pub account: LaunchAccount,
    pub working_dir: PathBuf,
}

/// Existing editor shortcuts keep their serialized account reference. An
/// independent login is identified solely by its Cockpit CLI login ID.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum LaunchAccount {
    Personal {
        #[serde(rename = "cliLoginId")]
        id: String,
    },
    Editor(AccountRef),
}

#[derive(Deserialize, Serialize)]
pub(crate) struct LaunchRequest {
    data_dir: PathBuf,
    account: LaunchAccount,
    working_dir: PathBuf,
    instance_id: Option<uuid::Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resume: Option<sessions::SessionRef>,
    #[serde(default)]
    recover: bool,
    language: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    custom_command: Option<String>,
}

fn read_account(data_dir: &Path, reference: &AccountRef) -> Result<CodebuddyAccount, String> {
    let id = &reference.account_id;
    if id.is_empty()
        || id.contains("..")
        || !id
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || b"._-".contains(&ch))
    {
        return Err("accountMissing".into());
    }

    let path = data_dir
        .join(reference.region.account_dir())
        .join(format!("{id}.json"));
    if !path.is_file() {
        return Err("accountMissing".into());
    }
    let account: CodebuddyAccount = secure_account_storage::read_account_file_readonly(
        &path,
        &data_dir.join(super::account_file_crypto::KEY_FILE),
    )
    .map_err(|_| "accountUnreadable")?;
    if account.id != *id {
        return Err("accountMissing".into());
    }
    Ok(account)
}

fn valid_working_dir(path: &Path) -> bool {
    path.is_absolute() && path.is_dir()
}

fn parse_instances(content: &str) -> Result<Vec<Instance>, String> {
    serde_json::from_str(content).map_err(|_| "storageError".into())
}

pub(crate) fn list_instances() -> Result<Vec<Instance>, String> {
    let path = account::get_data_dir()
        .map_err(|_| "storageError")?
        .join(INSTANCES_FILE);
    match fs::read_to_string(path) {
        Ok(content) => parse_instances(&content),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err("storageError".into()),
    }
}

fn update_instances<F>(data_dir: &Path, edit: F) -> Result<Vec<Instance>, String>
where
    F: FnOnce(&mut Vec<Instance>) -> Result<(), &'static str>,
{
    let mut updated = Vec::new();
    atomic_write::update_string_atomic(&data_dir.join(INSTANCES_FILE), |current| {
        let mut instances = current
            .map(parse_instances)
            .transpose()?
            .unwrap_or_default();
        edit(&mut instances)?;
        let content = serde_json::to_string_pretty(&instances).map_err(|_| "storageError")?;
        updated = instances;
        Ok(content)
    })
    .map_err(|error| {
        if error == "instanceMissing" {
            error
        } else {
            super::logger::log_warn(&format!("[CodeBuddy CLI] Instance write failed: {error}"));
            "storageError".into()
        }
    })?;
    Ok(updated)
}

pub(crate) fn save_instance(draft: InstanceDraft) -> Result<Vec<Instance>, String> {
    let data_dir = account::get_data_dir().map_err(|_| "storageError")?;
    let name = super::instance_store::normalize_name(&draft.name).map_err(|_| "nameRequired")?;
    if !valid_working_dir(&draft.working_dir) {
        return Err("workingDirInvalid".into());
    }
    match &draft.account {
        LaunchAccount::Editor(reference) => { read_account(&data_dir, reference)?; }
        LaunchAccount::Personal { id } => { personal::home(id)?; }
    }
    let id = draft.id.unwrap_or_else(uuid::Uuid::new_v4);
    let instance = Instance {
        id,
        name,
        account: draft.account,
        working_dir: draft.working_dir,
    };
    update_instances(&data_dir, |instances| {
        if let Some(id) = draft.id {
            let existing = instances
                .iter_mut()
                .find(|instance| instance.id == id)
                .ok_or("instanceMissing")?;
            *existing = instance;
        } else {
            instances.push(instance);
        }
        Ok(())
    })
}

pub(crate) fn remove_instance(id: uuid::Uuid) -> Result<Vec<Instance>, String> {
    let data_dir = account::get_data_dir().map_err(|_| "storageError")?;
    update_instances(&data_dir, |instances| {
        let index = instances
            .iter()
            .position(|instance| instance.id == id)
            .ok_or("instanceMissing")?;
        instances.remove(index);
        Ok(())
    })
}

fn launch_profile_dir(request: &LaunchRequest) -> PathBuf {
    if let Some(id) = request.instance_id {
        return request
            .data_dir
            .join("codebuddy_cli_profiles/instances")
            .join(id.to_string());
    }
    account_profile_dir(&request.data_dir, &request.account)
}

fn account_profile_dir(data_dir: &Path, account: &LaunchAccount) -> PathBuf {
    let (folder, id) = match account {
        LaunchAccount::Editor(account) => (account.region.account_dir(), &account.account_id),
        LaunchAccount::Personal { id } => ("codebuddy_cli", id),
    };
    let digest = Sha256::digest(id.as_bytes());
    data_dir
        .join("codebuddy_cli_profiles/accounts")
        .join(folder)
        .join(format!("{digest:x}"))
}

pub(crate) fn working_dir(account: &LaunchAccount) -> Result<Option<PathBuf>, String> {
    let data_dir = account::get_data_dir().map_err(|_| "storageError")?;
    read_working_dir(&data_dir, account)
}

fn read_working_dir(data_dir: &Path, account: &LaunchAccount) -> Result<Option<PathBuf>, String> {
    let path = account_profile_dir(data_dir, account).join(WORKING_DIR_FILE);
    match fs::read_to_string(path) {
        Ok(content) => serde_json::from_str(&content).map_err(|_| "storageError".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("storageError".into()),
    }
}

fn credential(data_dir: &Path, reference: &AccountRef) -> Result<String, String> {
    let account = read_account(data_dir, reference)?;
    let token = account.access_token.trim();
    if token.is_empty() || token.contains('\0') {
        return Err("credentialMissing".into());
    }
    Ok(token.to_owned())
}

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum LaunchTarget {
    Instance {
        id: uuid::Uuid,
        working_dir: Option<PathBuf>,
        cli_login_id: Option<String>,
    },
    Session {
        cli_login_id: String,
        session: sessions::SessionRef,
        working_dir: Option<PathBuf>,
    },
    Account {
        account: LaunchAccount,
        working_dir: Option<PathBuf>,
        #[serde(default)]
        remember_working_dir: bool,
    },
}

impl LaunchTarget {
    pub(crate) fn remembers_working_dir(&self) -> bool {
        match self {
            Self::Instance { working_dir, .. } => working_dir.is_some(),
            Self::Session { .. } => false,
            Self::Account {
                remember_working_dir,
                ..
            } => *remember_working_dir,
        }
    }
}

pub(crate) fn prepare_launch(
    target: LaunchTarget,
    custom_command: Option<String>,
) -> Result<LaunchRequest, String> {
    let data_dir = crate::modules::account::get_data_dir().map_err(|_| "storageError")?;
    let mut resume = None;
    let mut recover = false;
    let (account, working_dir, instance_id) = match target {
        LaunchTarget::Session { cli_login_id, session, working_dir } => {
            let original = sessions::verify(&personal::home(&cli_login_id)?, &session)?;
            let cwd = if let Some(chosen) = working_dir {
                recover = true;
                sessions::restore::canonical(&chosen)?
            } else {
                if !sessions::restore::matches(&original, &session.project) {
                    return Err("workingDirInvalid".into());
                }
                original
            };
            resume = Some(session);
            (LaunchAccount::Personal { id: cli_login_id }, cwd, None)
        }
        LaunchTarget::Instance { id, working_dir, cli_login_id } => {
            let instance = list_instances()?
                .into_iter()
                .find(|instance| instance.id == id)
                .ok_or("instanceMissing")?;
            if let Some(expected) = cli_login_id {
                if instance.account != (LaunchAccount::Personal { id: expected }) {
                    return Err("instanceMissing".into());
                }
            }
            (
                instance.account,
                working_dir.unwrap_or(instance.working_dir),
                Some(id),
            )
        }
        LaunchTarget::Account {
            account,
            working_dir,
            ..
        } => (
            account,
            working_dir
                .or_else(dirs::home_dir)
                .ok_or("workingDirInvalid")?,
            None,
        ),
    };
    if !valid_working_dir(&working_dir) {
        return Err("workingDirInvalid".into());
    }
    let custom_command = match &account {
        LaunchAccount::Editor(reference) => {
            find_cli().ok_or("cliMissing")?;
            credential(&data_dir, reference)?;
            custom_command.filter(|value| !value.trim().is_empty())
        }
        LaunchAccount::Personal { id } => {
            // Validate before handing off, then resolve the same ID again in
            // the terminal process, including for a previously copied command.
            super::codex_native_api::workbuddy_cli::accounts::terminal_command(&data_dir, id)?;
            None
        }
    };
    Ok(LaunchRequest {
        data_dir,
        account,
        working_dir,
        instance_id,
        resume,
        recover,
        language: super::config::get_user_config().language,
        custom_command,
    })
}

impl LaunchRequest {
    // Resolve a recovery only on a real launch. Merely previewing or copying
    // the command must not create a duplicate history file.
    pub(crate) fn prepare_recovery(&mut self) -> Result<(), String> {
        if !self.recover { return Ok(()); }
        let (LaunchAccount::Personal { id }, Some(session)) = (&self.account, &self.resume) else {
            return Err("sessionMissing".into());
        };
        personal::terminal_command(&self.data_dir, id)?;
        let home = personal::saved_home(&self.data_dir, id)?;
        self.resume = Some(sessions::restore::copy_into(&home, session, &self.working_dir)?);
        self.recover = false;
        Ok(())
    }

    pub(crate) fn remember_working_dir(&self) -> Result<(), String> {
        if let Some(id) = self.instance_id {
            update_instances(&self.data_dir, |instances| {
                let instance = instances
                    .iter_mut()
                    .find(|instance| instance.id == id && instance.account == self.account)
                    .ok_or("instanceMissing")?;
                instance.working_dir.clone_from(&self.working_dir);
                Ok(())
            })?;
            return Ok(());
        }
        let directory = account_profile_dir(&self.data_dir, &self.account);
        fs::create_dir_all(&directory).map_err(|_| "storageError")?;
        let content = serde_json::to_string(&self.working_dir).map_err(|_| "storageError")?;
        atomic_write::write_secret_string_atomic_if_changed(
            &directory.join(WORKING_DIR_FILE),
            &content,
        )
        .map_err(|_| "storageError")?;
        Ok(())
    }

    pub(crate) fn encode(&self) -> Result<String, String> {
        serde_json::to_vec(self)
            .map(|data| URL_SAFE_NO_PAD.encode(data))
            .map_err(|_| "launchFailed".into())
    }

    fn decode(encoded: &str) -> Result<Self, String> {
        let decoded = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| "launchFailed")?;
        serde_json::from_slice(&decoded).map_err(|_| "launchFailed".into())
    }

    fn cli_command(&self) -> Result<Command, String> {
        if !valid_working_dir(&self.working_dir) {
            return Err("workingDirInvalid".into());
        }
        let account = match &self.account {
            LaunchAccount::Personal { id } => {
                let mut command = super::codex_native_api::workbuddy_cli::accounts::terminal_command(
                    &self.data_dir,
                    id,
                )?;
                if let Some(session) = &self.resume {
                    // A previously copied launch command is not proof of ownership.
                    let home = personal::saved_home(&self.data_dir, id)?;
                    if sessions::verify(&home, session)? != self.working_dir
                        || !sessions::restore::matches(&self.working_dir, &session.project) {
                        return Err("sessionMissing".into());
                    }
                    command.arg("--resume").arg(&session.session_id);
                }
                command.current_dir(&self.working_dir);
                return Ok(command);
            }
            LaunchAccount::Editor(account) => account,
        };
        let binary = find_cli().ok_or("cliMissing")?;
        let binary = binary.as_path();
        let token = credential(&self.data_dir, account)?;
        let profile = launch_profile_dir(self);
        fs::create_dir_all(&profile).map_err(|_| "storageError")?;

        let mut command = if let Some(script) = &self.custom_command {
            #[cfg(unix)]
            let mut shell = Command::new("/bin/sh");
            #[cfg(unix)]
            shell.args(["-c", script.as_str()]);
            #[cfg(target_os = "windows")]
            let mut shell = Command::new("powershell");
            #[cfg(target_os = "windows")]
            {
                let encoded = base64::engine::general_purpose::STANDARD.encode(
                    script
                        .encode_utf16()
                        .flat_map(u16::to_le_bytes)
                        .collect::<Vec<_>>(),
                );
                shell.args(["-NoProfile", "-EncodedCommand", &encoded]);
            }
            shell
        } else {
            #[cfg(not(target_os = "windows"))]
            let cli = Command::new(binary);
            #[cfg(target_os = "windows")]
            let cli = windows_cli_command(binary)?;
            cli
        };
        if let Some(directory) = binary
            .parent()
            .filter(|dir| self.custom_command.is_some() || cfg!(unix) && dir.join("node").is_file())
        {
            // npm scripts can need Node installed next to the CLI.
            let path = std::env::var_os("PATH").unwrap_or_default();
            let dirs = std::iter::once(directory.to_path_buf()).chain(std::env::split_paths(&path));
            if let Ok(path) = std::env::join_paths(dirs) {
                command.env("PATH", path);
            }
        }
        command
            .current_dir(&self.working_dir)
            .env_remove("CODEBUDDY_AUTH_SESSION_FILE_DESCRIPTOR")
            .env_remove("CODEBUDDY_AUTH_TOKEN_FILE_DESCRIPTOR")
            .env_remove("CODEBUDDY_AUTH_SNAPSHOT_PATH")
            .env_remove("CODEBUDDY_API_KEY_FILE_DESCRIPTOR")
            .env_remove("CODEBUDDY_COPILOT_INTERNET_ENVIRONMENT")
            .env_remove("CODEBUDDY_API_KEY")
            .env_remove("CODEBUDDY_BASE_URL")
            .env_remove("CODEBUDDY_CUSTOM_HEADERS")
            .env("CODEBUDDY_CONFIG_DIR", profile)
            .env("CODEBUDDY_AUTH_TOKEN", token);
        if account.region == Region::China {
            command.env("CODEBUDDY_INTERNET_ENVIRONMENT", "internal");
        } else {
            // The official CLI defaults to international and resolves enterprise regions from the token.
            command.env_remove("CODEBUDDY_INTERNET_ENVIRONMENT");
        }
        Ok(command)
    }
}

#[cfg(target_os = "windows")]
fn windows_cli_command(binary: &Path) -> Result<Command, String> {
    use std::os::windows::process::CommandExt;

    if binary
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("cmd"))
    {
        let interpreter = std::env::var_os("ComSpec").ok_or("launchFailed")?;
        let mut command = Command::new(interpreter);
        command.args(["/d", "/v:off", "/s", "/c"]);
        // Pass the path through an environment variable. Expansion is one pass,
        // so metacharacters in the path cannot become cmd.exe syntax.
        command.env("COCKPIT_CODEBUDDY_CLI_BINARY", binary);
        command.raw_arg(r#"""%COCKPIT_CODEBUDDY_CLI_BINARY%"""#);
        return Ok(command);
    }
    Ok(Command::new(binary))
}

pub(crate) fn find_cli() -> Option<PathBuf> {
    let configured = super::config::get_user_config().codebuddy_cli_path;
    if configured.is_empty() {
        return detect_cli();
    }
    let path = PathBuf::from(configured);
    crate::commands::cli_launch_path::executable_file(&path).then_some(path)
}

pub(crate) fn detect_cli() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let names = [
        "codebuddy.exe",
        "codebuddy.cmd",
        "codebuddy-code.cmd",
        "cbc.exe",
        "cbc.cmd",
    ];
    #[cfg(not(target_os = "windows"))]
    let names = ["codebuddy", "codebuddy-code", "cbc"];

    let mut dirs = super::codex_wakeup::collect_runtime_search_dirs();
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".codebuddy").join("bin"));
    }
    #[cfg(target_os = "windows")]
    if let Some(local_app_data) = dirs::data_local_dir() {
        dirs.push(local_app_data.join("codebuddy").join("bin"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    dirs.push(PathBuf::from("/usr/local/bin"));

    dirs.into_iter()
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|candidate| {
            let Ok(meta) = candidate.metadata() else {
                return false;
            };
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                meta.is_file() && meta.permissions().mode() & 0o111 != 0
            }
            #[cfg(not(unix))]
            meta.is_file()
        })
}

fn attach_parent_console_if_needed() {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn run_launch_request(mut request: LaunchRequest) -> Result<i32, String> {
    let mut command = match request.prepare_recovery().and_then(|_| request.cli_command()) {
        Ok(command) => command,
        Err(error) => return Ok(report_terminal_error(&request.language, &error)),
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let _ = command.exec();
        Ok(report_terminal_error(&request.language, "launchFailed"))
    }
    #[cfg(target_os = "windows")]
    {
        use std::process::Stdio;
        // Write access is required for Node to switch the console input to raw mode.
        let input = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("CONIN$")
            .map_err(|_| "launchFailed")?;
        // Read access is required: Node-based CLIs detect the console through `GetConsoleMode`,
        // which fails on a write-only handle and makes them exit in non-interactive print mode.
        let output = || {
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open("CONOUT$")
                .map_err(|_| "launchFailed")
        };
        command
            .stdin(Stdio::from(input))
            .stdout(Stdio::from(output()?))
            .stderr(Stdio::from(output()?));
        // This CLI is explicitly interactive and must inherit the attached console.
        Ok(match command.status() {
            Ok(status) => status.code().unwrap_or(1),
            Err(_) => report_terminal_error(&request.language, "launchFailed"),
        })
    }
}

pub(crate) fn run_from_terminal(encoded: &str) -> Result<i32, String> {
    attach_parent_console_if_needed();
    let request = LaunchRequest::decode(encoded)?;
    run_launch_request(request)
}

pub(crate) fn run_follow_pointer_from_terminal(pointer_file: &Path) -> i32 {
    attach_parent_console_if_needed();
    let Some(pointer) = super::codebuddy_terminal_follow::read_valid_pointer(pointer_file) else {
        return FOLLOW_FALLTHROUGH_EXIT_CODE;
    };
    if read_account(
        &pointer.data_dir,
        &AccountRef {
            region: pointer.region,
            account_id: pointer.account_id.clone(),
        },
    )
    .is_err()
    {
        return FOLLOW_FALLTHROUGH_EXIT_CODE;
    }
    let working_dir = std::env::current_dir()
        .ok()
        .filter(|dir| valid_working_dir(dir))
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| pointer.data_dir.clone());
    let language = pointer.language.clone();
    let request = LaunchRequest {
        data_dir: pointer.data_dir,
        account: LaunchAccount::Editor(AccountRef {
            region: pointer.region,
            account_id: pointer.account_id,
        }),
        working_dir,
        instance_id: None,
        resume: None,
        recover: false,
        language: pointer.language,
        custom_command: None,
    };
    run_launch_request(request)
        .unwrap_or_else(|error| report_terminal_error(&language, &error))
}

pub(crate) fn report_terminal_error(lang: &str, code: &str) -> i32 {
    use std::io::Write;
    let key = match code {
        "cliLoginRequired" => "common.shared.oauth.reauthorizationRequired".to_owned(),
        "cliRuntimeMissing" => "codebuddyCliLogin.runtime".to_owned(),
        _ => format!("codebuddyCli.errors.{code}"),
    };
    let message = super::i18n::translate(lang, &key, &[]);
    #[cfg(target_os = "windows")]
    if let Ok(mut output) = fs::OpenOptions::new().write(true).open("CONOUT$") {
        let _ = writeln!(output, "{message}");
        return 1;
    }
    let _ = writeln!(io::stderr(), "{message}");
    1
}
