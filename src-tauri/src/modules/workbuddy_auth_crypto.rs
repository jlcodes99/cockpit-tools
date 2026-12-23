//! WorkBuddy 5.6 field encryption, verified against the installed desktop client.
//! The official Electron native binding provides the build key in Node mode;
//! no GUI, Keychain access, network, keyblob creation or persistent key copy.

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::{engine::general_purpose::STANDARD, Engine};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

const KEY_TIMEOUT: Duration = Duration::from_secs(5);
const KEY_TTL: Duration = Duration::from_secs(60);
const KEY_RETRY_COOLDOWN: Duration = Duration::from_secs(5);
const BINDING_UNAVAILABLE_EXIT_CODE: i32 = 3;
const PREPARING: &str = "workbuddy.errors.keyPreparing";
const KEY_TIMEOUT_MESSAGE: &str = "workbuddy.errors.keyReadTimedOut";
const KEY_MISMATCH: &str = "WorkBuddy 官方加密密钥已变化，正在重新准备，请稍后重试";
const INVALID: &str =
    "WorkBuddy 官方加密字段校验失败，已停止覆盖，请更新或重新登录官方客户端后重试";
const UNSUPPORTED: &str = "WorkBuddy 官方加密格式不受支持，已停止覆盖，请更新 Cockpit Tools 后重试";
// Keep the payload confined to an anonymous pipe. Never log stdout/stderr or
// pass key material in arguments/environment. Hash the base64 TEXT, not bytes.
const KEY_SCRIPT: &str = r#"
let storage;
try {
  if (typeof process._linkedBinding !== 'function') process.exit(3);
  storage = process._linkedBinding('electron_browser_workbuddy_storage');
} catch (_) { process.exit(3); }
try {
  const c = require('crypto');
  const p = JSON.parse(storage.loggerGet());
  if (p.version !== 1 || typeof p.atRestSecretKey !== 'string') process.exit(2);
  const b = Buffer.from(p.atRestSecretKey, 'base64');
  if (b.length !== 32 || b.toString('base64') !== p.atRestSecretKey || b.every(x => x === 0)) process.exit(2);
  const key = c.createHash('sha256').update(p.atRestSecretKey, 'utf8').digest();
  process.stdout.write(key.toString('base64') + '\n', () => process.exit(0));
  key.fill(0); b.fill(0);
} catch (_) { process.exit(2); }
"#;

struct OfficialKey {
    bytes: [u8; 32],
    id: String,
}

impl OfficialKey {
    fn new(bytes: [u8; 32]) -> Self {
        let id = format!("{:x}", Sha256::digest(bytes))[..16].to_owned();
        Self { bytes, id }
    }

    fn aad(&self) -> Vec<u8> {
        let mut bytes = b"WB-AAD\0\x01".to_vec();
        for value in ["WBEV1", "sym-v1"] {
            bytes.extend_from_slice(&(value.len() as u32).to_be_bytes());
            bytes.extend_from_slice(value.as_bytes());
        }
        bytes.extend_from_slice(&1u32.to_be_bytes());
        bytes.extend_from_slice(&(self.id.len() as u32).to_be_bytes());
        bytes.extend_from_slice(self.id.as_bytes());
        bytes.extend_from_slice(&[2, 0, 0]); // field framing, no sequence/final
        bytes
    }

    fn open(&self, wrapper: &Value) -> Result<String, String> {
        let obj = wrapper.as_object().ok_or(INVALID)?;
        if obj.len() != 2 || obj.get("$wbEncrypted") != Some(&json!(1)) {
            return Err(UNSUPPORTED.into());
        }
        let encoded = obj.get("envelope").and_then(Value::as_str).ok_or(INVALID)?;
        let envelope: Envelope =
            serde_json::from_slice(&decode_base64(encoded)?).map_err(|_| INVALID.to_string())?;
        if envelope.suite != 1 {
            return Err(UNSUPPORTED.into());
        }
        if envelope.key_id != self.id {
            return Err(KEY_MISMATCH.into());
        }
        let nonce = decode_base64(&envelope.nonce)?;
        let tag = decode_base64(&envelope.auth_tag)?;
        if nonce.len() != 12 || tag.len() != 16 {
            return Err(INVALID.into());
        }
        let mut ciphertext = decode_base64(&envelope.ciphertext)?;
        ciphertext.extend_from_slice(&tag);
        let cipher = Aes256Gcm::new_from_slice(&self.bytes).map_err(|_| INVALID)?;
        let plaintext = cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &ciphertext,
                    aad: &self.aad(),
                },
            )
            .map_err(|_| INVALID)?;
        String::from_utf8(plaintext).map_err(|_| INVALID.into())
    }

    fn seal(&self, plaintext: &str) -> Result<Value, String> {
        let mut nonce = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce);
        let cipher = Aes256Gcm::new_from_slice(&self.bytes).map_err(|_| INVALID)?;
        let sealed = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: plaintext.as_bytes(),
                    aad: &self.aad(),
                },
            )
            .map_err(|_| INVALID)?;
        let split = sealed.len() - 16;
        let envelope = Envelope {
            suite: 1,
            key_id: self.id.clone(),
            nonce: STANDARD.encode(nonce),
            auth_tag: STANDARD.encode(&sealed[split..]),
            ciphertext: STANDARD.encode(&sealed[..split]),
        };
        let bytes = serde_json::to_vec(&envelope).map_err(|_| INVALID)?;
        Ok(json!({ "$wbEncrypted": 1, "envelope": STANDARD.encode(bytes) }))
    }
}

impl Drop for OfficialKey {
    fn drop(&mut self) {
        self.bytes.fill(0);
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Envelope {
    suite: u32,
    key_id: String,
    nonce: String,
    auth_tag: String,
    ciphertext: String,
}

fn decode_base64(encoded: &str) -> Result<Vec<u8>, String> {
    if encoded.len() > 16 * 1024 * 1024 {
        return Err(INVALID.into());
    }
    let bytes = STANDARD.decode(encoded).map_err(|_| INVALID)?;
    if STANDARD.encode(&bytes) != encoded {
        return Err(INVALID.into());
    }
    Ok(bytes)
}

#[derive(Default)]
struct KeyState {
    key: Option<Arc<OfficialKey>>,
    loaded_at: Option<Instant>,
    loading: bool,
    failure: Option<(Instant, String)>,
}
type KeyCache = (Mutex<KeyState>, Condvar);

static KEY_STATE: LazyLock<KeyCache> =
    LazyLock::new(|| (Mutex::new(KeyState::default()), Condvar::new()));

static INTERNATIONAL_KEY_STATE: LazyLock<KeyCache> =
    LazyLock::new(|| (Mutex::new(KeyState::default()), Condvar::new()));

fn key_state(international: bool) -> &'static KeyCache {
    if international {
        &INTERNATIONAL_KEY_STATE
    } else {
        &KEY_STATE
    }
}

/// Windows WorkBuddy 5.12+ separates the launcher from the Electron executable.
#[cfg(any(target_os = "windows", test))]
fn versioned_node_executable(
    path: &std::path::Path,
    launcher_name: &str,
    app_name: &str,
) -> std::path::PathBuf {
    let launcher = if path.is_dir() {
        path.join(launcher_name)
    } else {
        path.to_path_buf()
    };
    let Some(parent) = launcher
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
    else {
        return launcher;
    };
    let Ok(entries) = std::fs::read_dir(parent.join("versions")) else {
        return launcher;
    };
    entries
        .flatten()
        .filter_map(|entry| {
            if !entry.file_type().ok()?.is_dir() {
                return None;
            }
            let version = entry
                .file_name()
                .to_str()?
                .split('.')
                .map(str::parse::<u32>)
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            let executable = entry.path().join(app_name);
            executable.is_file().then_some((version, executable))
        })
        .max_by(|(left, _), (right, _)| left.cmp(right))
        .map(|(_, executable)| executable)
        .unwrap_or(launcher)
}

/// Resolve the versioned Electron executable used for WorkBuddy AI key reads.
/// The launcher remains the executable used for starting and stopping the app.
#[cfg(any(target_os = "windows", test))]
fn official_ai_node_executable(path: &std::path::Path) -> std::path::PathBuf {
    versioned_node_executable(path, "WorkBuddyAI.exe", "WorkBuddyAI-app.exe")
}

#[cfg(any(target_os = "windows", test))]
pub(super) fn official_node_executable(path: &std::path::Path) -> std::path::PathBuf {
    versioned_node_executable(path, "WorkBuddy.exe", "WorkBuddy-app.exe")
}

fn load_official_key(international: bool) -> Result<OfficialKey, String> {
    let locale = super::config::get_user_config().language;
    let executable = if international {
        let launcher = super::workbuddy_ai_account::resolve_executable()?;
        #[cfg(target_os = "windows")]
        let launcher = official_ai_node_executable(&launcher);
        launcher
    } else {
        let launcher = super::process::resolve_workbuddy_launch_path()
            .map_err(|error| super::process::format_workbuddy_app_path_error(error, &locale))?;
        #[cfg(target_os = "windows")]
        let launcher = official_node_executable(&launcher);
        launcher
    };
    let mut command = Command::new(executable);
    command
        .env("ELECTRON_RUN_AS_NODE", "1")
        .env_remove("NODE_OPTIONS")
        .args(["-e", KEY_SCRIPT])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    run_key_command(command, KEY_TIMEOUT, &locale)
}

fn key_message(key: &str) -> String {
    super::i18n::translate(&super::config::get_user_config().language, key, &[])
}

fn run_key_command(
    command: Command,
    timeout: Duration,
    locale: &str,
) -> Result<OfficialKey, String> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
    // The timeout covers both child exit and pipe reads (including inherited
    // stdout handles), and dropping a timed-out child kills the helper.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| INVALID)?;
    let program = std::path::PathBuf::from(command.get_program());
    let process_failed = || {
        super::i18n::translate(
            locale,
            "workbuddy.errors.keyProcessFailed",
            &[("path", &program.to_string_lossy())],
        )
    };
    let mut output = runtime.block_on(async {
        let mut command = tokio::process::Command::from(command);
        command.kill_on_drop(true);
        let mut child = command.spawn().map_err(|_| process_failed())?;
        let stdout = child.stdout.take().ok_or(INVALID)?;
        tokio::time::timeout(timeout, async {
            let read = async {
                let mut output = Vec::new();
                // A descendant may inherit stdout after the helper exits. Read
                // the bounded frame, not EOF, and still require a successful exit.
                BufReader::new(stdout.take(65)).read_until(b'\n', &mut output).await?;
                if output.last() == Some(&b'\n') { output.pop(); }
                Ok::<_, std::io::Error>(output)
            };
            let (status, output) = tokio::try_join!(child.wait(), read).map_err(|_| INVALID)?;
            if status.code() == Some(BINDING_UNAVAILABLE_EXIT_CODE) {
                return Err(super::i18n::translate(
                    locale,
                    "workbuddy.errors.keyBindingUnavailable",
                    &[],
                ));
            }
            if !status.success() {
                return Err(process_failed());
            }
            Ok(output)
        })
        .await
        .map_err(|_| super::i18n::translate(locale, KEY_TIMEOUT_MESSAGE, &[]))?
    })?;
    let result = (|| {
        if output.len() != 44 {
            return Err(INVALID.to_string());
        }
        let encoded = std::str::from_utf8(&output).map_err(|_| INVALID)?;
        let mut decoded = decode_base64(encoded)?;
        let result = <[u8; 32]>::try_from(decoded.as_slice())
            .map(OfficialKey::new)
            .map_err(|_| INVALID.to_string());
        decoded.fill(0);
        result
    })();
    output.fill(0);
    result
}

fn finish_load(
    (lock, changed): &KeyCache,
    result: Result<OfficialKey, String>,
) -> Result<(), String> {
    let mut state = lock.lock().map_err(|_| INVALID)?;
    state.loading = false;
    let result = match result {
        Ok(key) => {
            state.key = Some(Arc::new(key));
            state.loaded_at = Some(Instant::now());
            state.failure = None;
            Ok(())
        }
        Err(error) => {
            state.failure = Some((Instant::now(), error.clone()));
            Err(error)
        }
    };
    changed.notify_all();
    result
}

/// Only call on a blocking worker. Concurrent preparations share one helper,
/// and failures remain retryable without restarting the host.
pub(crate) fn prepare() -> Result<(), String> {
    prepare_with_loader(false, || load_official_key(false))
}

pub(super) fn prepare_international() -> Result<(), String> {
    prepare_with_loader(true, || load_official_key(true))
}

fn prepare_with_loader(
    international: bool,
    load: impl FnOnce() -> Result<OfficialKey, String>,
) -> Result<(), String> {
    let cache = key_state(international);
    let (lock, changed) = cache;
    let mut state = lock.lock().map_err(|_| INVALID)?;
    if state.loading {
        let (next, wait) = changed
            .wait_timeout_while(state, KEY_TIMEOUT, |s| s.loading)
            .map_err(|_| INVALID)?;
        state = next;
        if wait.timed_out() && state.loading {
            let previous_error = state.failure.as_ref().map(|(_, error)| error.clone());
            drop(state);
            return Err(previous_error.unwrap_or_else(|| key_message(KEY_TIMEOUT_MESSAGE)));
        }
    }
    if let Some((at, error)) = &state.failure {
        if at.elapsed() < KEY_RETRY_COOLDOWN {
            return Err(error.clone());
        }
    }
    if state.loaded_at.is_some_and(|at| at.elapsed() < KEY_TTL) && state.key.is_some() {
        return Ok(());
    }
    state.loading = true;
    drop(state);
    finish_load(cache, load())
}

/// UI/tray reads never synchronously wait for an external process.
fn cached_key(international: bool) -> Result<Arc<OfficialKey>, String> {
    let cache = key_state(international);
    cached_key_or_start(cache, || {
        std::thread::Builder::new()
            .name("workbuddy-auth-key".into())
            .spawn(move || {
                let _ = finish_load(cache, load_official_key(international));
            })
            .map(|_| ())
    })
}

fn cached_key_or_start(
    cache: &KeyCache,
    start_load: impl FnOnce() -> std::io::Result<()>,
) -> Result<Arc<OfficialKey>, String> {
    let (lock, _) = cache;
    let mut state = lock.lock().map_err(|_| INVALID)?;
    if let Some(key) = &state.key {
        return Ok(key.clone());
    }

    let mut previous_error = None;
    let mut retry_allowed = true;
    if let Some((at, error)) = &state.failure {
        previous_error = Some(error.clone());
        retry_allowed = at.elapsed() >= KEY_RETRY_COOLDOWN;
    }
    let should_start = !state.loading && retry_allowed;
    if should_start {
        state.loading = true;
    }
    drop(state);

    if should_start && start_load().is_err() {
        let error = key_message("workbuddy.errors.keyWorkerFailed");
        let _ = finish_load(cache, Err(error.clone()));
        return Err(previous_error.unwrap_or(error));
    }

    // Keep the previous failure visible while the new attempt is in flight.
    Err(previous_error.unwrap_or_else(|| key_message(PREPARING)))
}

pub(crate) fn contains_encrypted_wrapper(value: &Value) -> bool {
    match value {
        Value::Object(obj) => {
            obj.contains_key("$wbEncrypted") || obj.values().any(contains_encrypted_wrapper)
        }
        Value::Array(items) => items.iter().any(contains_encrypted_wrapper),
        _ => false,
    }
}

fn decode_field(value: &mut Value, name: &str, key: &OfficialKey) -> Result<(), String> {
    if let Some(field) = value.get_mut(name) {
        if field.get("$wbEncrypted").is_some() {
            *field = Value::String(key.open(field)?);
        }
    }
    Ok(())
}

const ROOT_TOKEN_FIELDS: &[&str] = &[
    "accessToken",
    "access_token",
    "token",
    "refreshToken",
    "refresh_token",
];

fn decode_with_key(value: &mut Value, key: &OfficialKey, international: bool) -> Result<(), String> {
    if !international {
        for &name in ROOT_TOKEN_FIELDS {
            decode_field(value, name, key)?;
        }
    }
    if let Some(auth) = value.get_mut("auth") {
        for name in ["accessToken", "refreshToken"] {
            decode_field(auth, name, key)?;
        }
    }
    if let Some(account) = value.get_mut("account") {
        for name in ["phoneNumber", "departmentFullName", "nickname"] {
            decode_field(account, name, key)?;
        }
    }
    for name in ["accounts", "allAccounts"] {
        if let Some(items) = value.get_mut(name).and_then(Value::as_array_mut) {
            for item in items {
                for field in ["phoneNumber", "departmentFullName", "nickname"] {
                    decode_field(item, field, key)?;
                }
            }
        }
    }
    // Unknown encrypted paths cannot be safely round-tripped by this policy.
    // Refuse the transaction rather than persisting unknown secrets as plaintext.
    if contains_encrypted_wrapper(value) {
        return Err(UNSUPPORTED.into());
    }
    Ok(())
}

fn invalidate_key(international: bool, key: &Arc<OfficialKey>) {
    let (lock, _) = key_state(international);
    if let Ok(mut state) = lock.lock() {
        if state
            .key
            .as_ref()
            .is_some_and(|cached| Arc::ptr_eq(cached, key))
        {
            state.key = None;
            state.loaded_at = None;
            state.failure = Some((Instant::now(), KEY_MISMATCH.into()));
        }
    }
    let _ = cached_key(international); // subsequent reads retry after backoff; never block a UI read
}

pub(crate) fn decode_session(value: &Value) -> Result<Value, String> {
    decode_for_edition(value, false)
}

pub(super) fn decode_for_edition(value: &Value, international: bool) -> Result<Value, String> {
    let mut decoded = value.clone();
    if contains_encrypted_wrapper(value) {
        let key = cached_key(international)?;
        if let Err(error) = decode_with_key(&mut decoded, &key, international) {
            if error == KEY_MISMATCH {
                invalidate_key(international, &key);
            }
            return Err(error);
        }
    }
    Ok(decoded)
}

fn encode_account(value: &mut Value, key: &OfficialKey) -> Result<(), String> {
    for name in ["phoneNumber", "departmentFullName", "nickname"] {
        encode_field(value, name, key)?;
    }
    Ok(())
}

fn encode_field(value: &mut Value, name: &str, key: &OfficialKey) -> Result<(), String> {
    if let Some(field) = value.get_mut(name) {
        if let Some(plaintext) = field.as_str() {
            *field = key.seal(plaintext)?;
        } else if !field.is_null() {
            return Err(INVALID.into());
        }
    }
    Ok(())
}

fn encode_with_key(value: &Value, key: &OfficialKey) -> Result<Value, String> {
    if contains_encrypted_wrapper(value) {
        return Err(INVALID.into());
    }
    let mut encoded = value.clone();
    if let Some(auth) = encoded.get_mut("auth") {
        for name in ["accessToken", "refreshToken"] {
            encode_field(auth, name, key)?;
        }
    }
    if let Some(account) = encoded.get_mut("account") {
        encode_account(account, key)?;
    }
    for name in ["accounts", "allAccounts"] {
        if let Some(items) = encoded.get_mut(name).and_then(Value::as_array_mut) {
            for item in items {
                encode_account(item, key)?;
            }
        }
    }
    Ok(encoded)
}

fn encode_domestic_session(
    value: &Value,
    template: Option<&Value>,
    key: &OfficialKey,
) -> Result<Value, String> {
    let mut encoded = encode_with_key(value, key)?;
    // Preserve the persisted layout: mixed-format desktop files already
    // expose a root token, while wrapped root values must remain wrapped.
    if let Some(template) = template {
        for &name in ROOT_TOKEN_FIELDS {
            if template.get(name).is_some_and(contains_encrypted_wrapper) {
                encode_field(&mut encoded, name, key)?;
            }
        }
    }
    Ok(encoded)
}

pub(crate) fn encode_session(value: &Value, template: Option<&Value>) -> Result<Value, String> {
    encode_domestic_session(value, template, cached_key(false)?.as_ref())
}

pub(super) fn encode_for_edition(value: &Value, international: bool) -> Result<Value, String> {
    encode_with_key(value, cached_key(international)?.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_cache() -> KeyCache {
        (Mutex::new(KeyState::default()), Condvar::new())
    }

    #[test]
    fn first_read_reports_preparing_and_starts_only_one_load() {
        let cache = empty_cache();
        let first = cached_key_or_start(&cache, || Ok(())).err().unwrap();
        assert_eq!(first, key_message(PREPARING));
        assert!(cache.0.lock().unwrap().loading);

        let pending = cached_key_or_start(&cache, || panic!("load already running"));
        assert_eq!(pending.err().unwrap(), first);
    }

    #[test]
    fn cached_failure_stays_visible_during_cooldown_and_retry() {
        let cache = empty_cache();
        let failure = "test key helper failed";
        cache.0.lock().unwrap().failure =
            Some((Instant::now() - Duration::from_secs(2), failure.into()));
        let cooling_down = cached_key_or_start(&cache, || panic!("retry still cooling down"));
        assert_eq!(cooling_down.err().unwrap(), failure);

        cache.0.lock().unwrap().failure =
            Some((Instant::now() - KEY_RETRY_COOLDOWN, failure.into()));
        let retrying = cached_key_or_start(&cache, || Ok(()));
        assert_eq!(retrying.err().unwrap(), failure);
        assert!(cache.0.lock().unwrap().loading);

        let pending = cached_key_or_start(&cache, || panic!("retry already running"));
        assert_eq!(pending.err().unwrap(), failure);
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn missing_binding_exit_recommends_upgrade() {
        fn exiting_with(code: u8) -> Command {
            #[cfg(unix)]
            let mut command = {
                let mut shell = Command::new("/bin/sh");
                shell.args(["-c", &format!("exit {code}")]);
                shell
            };
            #[cfg(windows)]
            let mut command = {
                use std::os::windows::process::CommandExt;
                let mut shell = Command::new("cmd.exe");
                shell.args(["/d", "/c", &format!("exit /b {code}")]);
                shell.creation_flags(0x08000000);
                shell
            };
            command.stdout(Stdio::piped());
            command
        }

        let error = run_key_command(exiting_with(3), KEY_TIMEOUT, "en-US")
            .err()
            .unwrap();
        assert!(error.contains("does not support reading its encryption key in the background"));
        assert!(error.contains("Upgrade WorkBuddy to 5.12.0 or later"));

        let generic = run_key_command(exiting_with(2), KEY_TIMEOUT, "en-US")
            .err()
            .unwrap();
        assert!(generic.contains("Verify the client path"));
        assert!(!generic.contains("5.12.0"));
    }

    #[cfg(unix)]
    #[test]
    fn helper_frame_does_not_wait_for_an_inherited_pipe() {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "sleep 3 & printf '%s\\n' AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAE="])
            .stdout(Stdio::piped());
        assert!(run_key_command(cmd, Duration::from_secs(1), "en-US").is_ok());
        let mut short = Command::new("/bin/sh");
        short.args(["-c", "echo truncated"]).stdout(Stdio::piped());
        assert!(run_key_command(short, KEY_TIMEOUT, "en-US").is_err());
        let mut stuck = Command::new("/bin/sh");
        stuck.args(["-c", "echo truncated; exec sleep 2"]).stdout(Stdio::piped());
        assert!(run_key_command(stuck, Duration::from_millis(150), "en-US").is_err());
    }

    #[test]
    fn successful_retry_clears_failure_and_restores_encryption() {
        let cache = empty_cache();
        let _ = finish_load(&cache, Err("test key helper failed".into()));
        finish_load(&cache, Ok(OfficialKey::new([42; 32]))).unwrap();
        assert!(cache.0.lock().unwrap().failure.is_none());

        let key = cached_key_or_start(&cache, || panic!("key already available"))
            .ok()
            .unwrap();
        let original = json!({ "auth": { "accessToken": "test-token" } });
        let mut encrypted = encode_with_key(&original, &key).unwrap();
        assert!(contains_encrypted_wrapper(&encrypted));
        decode_with_key(&mut encrypted, &key, false).unwrap();
        assert_eq!(encrypted, original);
    }

    #[test]
    fn domestic_session_preserves_root_token_encoding_without_adding_copies() {
        let key = OfficialKey::new([42; 32]);
        let updated = json!({
            "accessToken": "target-access",
            "auth": {"accessToken": "target-access", "refreshToken": "target-refresh"}
        });
        let mixed = json!({"accessToken": "source"});
        let mut wrapped = json!({"accessToken": key.seal("source").unwrap()});
        let mut encoded = encode_domestic_session(&updated, Some(&mixed), &key).unwrap();
        assert_eq!(encoded["accessToken"], "target-access");
        assert!(encoded["auth"]["accessToken"].get("$wbEncrypted").is_some());
        assert!(encoded.get("refreshToken").is_none());
        encoded = encode_domestic_session(&updated, Some(&wrapped), &key).unwrap();
        assert!(encoded["accessToken"].get("$wbEncrypted").is_some());
        assert!(encoded.get("refreshToken").is_none());
        decode_with_key(&mut wrapped, &key, false).unwrap();
        assert_eq!(wrapped["accessToken"], "source");
        decode_with_key(&mut encoded, &key, false).unwrap();
        assert_eq!(encoded, updated);
    }

    #[test]
    fn windows_node_helper_prefers_latest_installed_version() {
        let install = tempfile::tempdir().unwrap();
        let launcher = install.path().join("WorkBuddy.exe");
        assert_eq!(official_node_executable(&launcher), launcher);
        assert_eq!(official_node_executable(install.path()), launcher);

        for version in ["5.9.1", "5.12.0", "5.12.1", "6.0.0", "pending"] {
            let dir = install.path().join("versions").join(version);
            std::fs::create_dir_all(&dir).unwrap();
            if version != "6.0.0" {
                std::fs::write(dir.join("WorkBuddy-app.exe"), []).unwrap();
            }
        }

        let electron = install.path().join("versions/5.12.1/WorkBuddy-app.exe");
        assert_eq!(official_node_executable(&launcher), electron);
        assert_eq!(official_node_executable(install.path()), electron);
    }

    #[test]
    fn windows_ai_node_helper_prefers_latest_installed_version() {
        let install = tempfile::tempdir().unwrap();
        let launcher = install.path().join("WorkBuddyAI.exe");
        std::fs::write(&launcher, []).unwrap();
        assert_eq!(official_ai_node_executable(&launcher), launcher);
        assert_eq!(official_ai_node_executable(install.path()), launcher);

        let domestic = install.path().join("versions/6.0.0/WorkBuddy-app.exe");
        std::fs::create_dir_all(domestic.parent().unwrap()).unwrap();
        std::fs::write(&domestic, []).unwrap();
        assert_eq!(official_ai_node_executable(&launcher), launcher);

        for version in ["5.9.1", "5.12.5", "pending"] {
            let dir = install.path().join("versions").join(version);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("WorkBuddyAI-app.exe"), []).unwrap();
        }

        let electron = install.path().join("versions/5.12.5/WorkBuddyAI-app.exe");
        assert_eq!(official_ai_node_executable(&launcher), electron);
        assert_eq!(official_ai_node_executable(install.path()), electron);
        assert_eq!(official_node_executable(install.path()), domestic);
    }
}
