//! CodeBuddy CLI（cbc）登录态文件读写。
//!
//! cbc 把登录态存在 `<CodeBuddyExtension>/Data/Public/auth/<product authentication.id>.info`，
//! 明文 JSON `{account, auth, accounts}`，启动时由 FileAuthenticationStorage 直接恢复。
//! 该路径由官方 `getBasePath()` 硬编码，不受 `CODEBUDDY_CONFIG_DIR` / `CODEBUDDY_DATA_ROOT` /
//! `CODEBUDDY_HOME` 影响，所以写入等于改本机所有 cbc 的登录态。
//!
//! 与扩展插件的存储完全独立：VS Code / JetBrains 插件不读本文件，cbc 也不读插件的
//! secret storage。两者只是账号体系相同。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::models::codebuddy::CodebuddyAccount;
use crate::modules::atomic_write;
use crate::modules::codebuddy_ext_session::build_account_obj;

/// cbc 登录态文件名：官方 `product.json` 的 `authentication.id` 加 `.info`。
pub const CLI_AUTH_FILE_NAME: &str = "Tencent-Cloud.coding-copilot.info";

/// 账号库里 `domain` 为空时的兜底域名（导入账号常见，CodeBuddy CN）。
pub const DEFAULT_DOMAIN_CN: &str = "www.codebuddy.cn";
/// 国际版账号库里 `domain` 为空时的兜底域名（官方 product.json 的 externalDomain）。
pub const DEFAULT_DOMAIN_INTERNATIONAL: &str = "www.codebuddy.ai";
const DEFAULT_DOMAIN: &str = DEFAULT_DOMAIN_CN;
static AUTH_WRITE_GATE: Mutex<()> = Mutex::new(());

/// 定位 cbc 登录态所在目录。
pub fn cli_auth_dir() -> Result<PathBuf, String> {
    Ok(extension_data_root()?
        .join("Data")
        .join("Public")
        .join("auth"))
}

/// 定位 cbc 登录态文件。
pub fn cli_auth_file_path() -> Result<PathBuf, String> {
    Ok(cli_auth_dir()?.join(CLI_AUTH_FILE_NAME))
}

fn extension_data_root() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    let root = dirs::home_dir()
        .ok_or("无法定位用户主目录")?
        .join("Library")
        .join("Application Support");
    #[cfg(target_os = "windows")]
    let root = dirs::data_local_dir().ok_or("无法定位本地数据目录")?;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let root = dirs::home_dir()
        .ok_or("无法定位用户主目录")?
        .join(".local")
        .join("share");
    Ok(root.join("CodeBuddyExtension"))
}

/// 登出标记：存在时 cbc 不恢复 session（官方 `getLogoutMarkerPath` 的规则）。
fn logout_marker_path(auth_file: &Path) -> PathBuf {
    PathBuf::from(format!("{}.logged-out", auth_file.to_string_lossy()))
}

fn jwt_claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD.decode(payload).ok()?;
    serde_json::from_slice(&decoded).ok()
}

fn remaining_secs(target_ms: i64, now_ms: i64) -> i64 {
    if target_ms > 0 {
        ((target_ms - now_ms) / 1000).max(0)
    } else {
        0
    }
}

/// refresh token 的失效时刻：读它自己的 `exp`，读不到就退回 access token 的有效期。
///
/// 不能写 0：cbc 会据此判断 refresh token 是否还能用，access token 过期后就再也刷不回来。
/// 也不能沿用既有文件里的值——那是上一个账号的，会让 cbc 误以为这个 refresh token 还能用。
fn refresh_expires_at(account: &CodebuddyAccount, expires_at: i64) -> i64 {
    if let Some(exp) = account
        .refresh_token
        .as_deref()
        .and_then(jwt_claims)
        .and_then(|claims| claims.get("exp").and_then(Value::as_i64))
    {
        return exp * 1000;
    }
    expires_at
}

/// SSO 会话状态：账号导入时可能带着，没有就从 access token 的 claim 里取。
fn session_state(account: &CodebuddyAccount, access_token: &str) -> String {
    // auth_raw 可能是完整 session（带 auth 包装），也可能就是 auth 对象本身，两种都要认。
    if let Some(raw) = account.auth_raw.as_ref() {
        let candidates = [
            raw.get("auth").and_then(|auth| auth.get("sessionState")),
            raw.get("sessionState"),
        ];
        for value in candidates.into_iter().flatten() {
            if let Some(text) = value.as_str().filter(|value| !value.is_empty()) {
                return text.to_string();
            }
        }
    }
    jwt_claims(access_token)
        .and_then(|claims| {
            claims
                .get("session_state")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_default()
}

fn setdefault(map: &mut Map<String, Value>, key: &str, value: Value) {
    if !map.contains_key(key) {
        map.insert(key.to_string(), value);
    }
}

/// 构造 cbc 登录态 JSON（merge 语义）。
///
/// 顶层只有 `account` / `auth` / `accounts` 三键——扩展插件载荷里的 `id` / `token` /
/// `converted` 不属于这个文件。以既有内容为底保留 cbc 的私有键，只覆盖账号身份与令牌。
pub fn build_cli_auth_json(account: &CodebuddyAccount, existing: Option<&str>) -> String {
    build_cli_auth_json_with_default_domain(account, existing, DEFAULT_DOMAIN)
}

/// 与 [`build_cli_auth_json`] 相同，但允许调用方指定账号缺少 `domain` 时的兜底域名。
///
/// 国际版与国内版共用同一个 cbc 登录态文件，区域由 `auth.domain` 决定；账号库里
/// 偶尔会缺 `domain`（导入账号），此时必须由切换入口按地区给出正确兜底，不能
/// 一律落到国内域名。账号自带 `domain` 时始终优先。
pub fn build_cli_auth_json_with_default_domain(
    account: &CodebuddyAccount,
    existing: Option<&str>,
    default_domain: &str,
) -> String {
    let domain = account
        .domain
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| default_domain.to_string());
    let access_token = account.access_token.clone();
    let refresh_token = account.refresh_token.clone().unwrap_or_default();
    let token_type = account
        .token_type
        .clone()
        .unwrap_or_else(|| "Bearer".to_string());
    let expires_at = account.expires_at.unwrap_or(0);
    let now = chrono::Utc::now().timestamp_millis();

    // 既有内容解析失败意味着 cbc 的私有字段会丢，必须留痕而不是静默重建。
    let mut root: Map<String, Value> = match existing {
        Some(raw) => match serde_json::from_str::<Value>(raw) {
            Ok(Value::Object(map)) => map,
            Ok(_) => {
                crate::modules::logger::log_warn(
                    "[CodeBuddy CLI Auth] 既有登录态不是 JSON 对象，按新载荷重建（cbc 私有字段将丢失）",
                );
                Map::new()
            }
            Err(error) => {
                crate::modules::logger::log_warn(&format!(
                    "[CodeBuddy CLI Auth] 既有登录态解析失败，按新载荷重建（cbc 私有字段将丢失）: {error}"
                ));
                Map::new()
            }
        },
        None => Map::new(),
    };

    let mut auth: Map<String, Value> = root
        .get("auth")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let mut account_obj = build_account_obj(account);
    if let Some(map) = account_obj.as_object_mut() {
        map.insert("lastLogin".to_string(), json!(true));
        setdefault(map, "uniqueUserId", json!(""));
        setdefault(map, "logOutEnable", json!(false));
    }

    auth.insert("accessToken".to_string(), json!(access_token));
    auth.insert("refreshToken".to_string(), json!(refresh_token));
    auth.insert("tokenType".to_string(), json!(token_type));
    auth.insert("domain".to_string(), json!(domain));
    auth.insert("expiresAt".to_string(), json!(expires_at));
    auth.insert("expiresIn".to_string(), json!(remaining_secs(expires_at, now)));
    let refresh_expires_at = refresh_expires_at(account, expires_at);
    auth.insert("refreshExpiresAt".to_string(), json!(refresh_expires_at));
    auth.insert(
        "refreshExpiresIn".to_string(),
        json!(remaining_secs(refresh_expires_at, now)),
    );
    auth.insert("lastRefreshTime".to_string(), json!(now));
    auth.insert(
        "sessionState".to_string(),
        json!(session_state(account, &access_token)),
    );

    root.insert("account".to_string(), account_obj.clone());
    root.insert("auth".to_string(), Value::Object(auth));
    // accounts[] 用替换语义只留注入的这个账号：cbc 只有一份 auth.accessToken，
    // 留着历史账号只会造出点不动的幽灵条目。
    root.insert("accounts".to_string(), json!([account_obj]));

    Value::Object(root).to_string()
}

/// 把账号写进本机默认的 cbc 登录态文件。
pub fn write_account_to_cli_auth_file(account: &CodebuddyAccount) -> Result<PathBuf, String> {
    write_account_to_cli_auth_file_with_default_domain(account, DEFAULT_DOMAIN)
}

/// 把账号写进本机默认的 cbc 登录态文件，并指定缺失 `domain` 时的地区兜底。
pub fn write_account_to_cli_auth_file_with_default_domain(
    account: &CodebuddyAccount,
    default_domain: &str,
) -> Result<PathBuf, String> {
    let auth_file = cli_auth_file_path()?;
    write_account_to_auth_file_at_with_default_domain(account, &auth_file, default_domain)?;
    Ok(auth_file)
}

/// 写入指定路径的 cbc 登录态文件。
pub(crate) fn write_account_to_auth_file_at(
    account: &CodebuddyAccount,
    auth_file: &Path,
) -> Result<(), String> {
    write_account_to_auth_file_at_with_default_domain(account, auth_file, DEFAULT_DOMAIN)
}

pub(crate) fn write_account_to_auth_file_at_with_default_domain(
    account: &CodebuddyAccount,
    auth_file: &Path,
    default_domain: &str,
) -> Result<(), String> {
    // 没有令牌就没有可注入的东西；放行只会让后续的回读校验恒真通过。
    if account.access_token.trim().is_empty() {
        return Err("账号缺少访问令牌，无法注入 CodeBuddy CLI".to_string());
    }
    let _guard = AUTH_WRITE_GATE
        .lock()
        .map_err(|_| "CodeBuddy CLI 登录态写入锁已损坏".to_string())?;

    let marker_path = logout_marker_path(auth_file);
    let marker_hash = match fs::read(&marker_path) {
        Ok(bytes) => Some(Sha256::digest(bytes).into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("读取 CodeBuddy CLI 登出标记失败: {error}")),
    };

    let existing = match fs::read(auth_file) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("读取现有 CodeBuddy CLI 登录信息失败: {error}")),
    };
    let existing_text = existing
        .as_deref()
        .map(std::str::from_utf8)
        .transpose()
        .map_err(|error| format!("现有 CodeBuddy CLI 登录信息不是 UTF-8 文本: {error}"))?;
    if let Some(text) = existing_text {
        // 必须是 JSON 对象：数组/标量虽然合法，但重建会丢掉 cbc 的全部私有字段，
        // 与「解析失败即中止」是同一条底线。
        match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(_)) => {}
            Ok(_) => {
                return Err("现有 CodeBuddy CLI 登录信息不是 JSON 对象，已停止覆盖".to_string())
            }
            Err(_) => {
                return Err("现有 CodeBuddy CLI 登录信息不是有效 JSON，已停止覆盖".to_string())
            }
        }
    }

    let content = build_cli_auth_json_with_default_domain(account, existing_text, default_domain);
    let injected_hash = Sha256::digest(content.as_bytes()).into();
    if let Some(existing_bytes) = existing.as_deref() {
        // cbc 刷新 token 时会回写这个文件：写入前再核对一次旧字节，避免覆盖掉它刚写下的新内容。
        let expected: [u8; 32] = Sha256::digest(existing_bytes).into();
        let written = atomic_write::write_secret_string_atomic_if_hash_matches(
            auth_file,
            expected,
            move || Ok(content),
        )?;
        if !written {
            return Err(
                "CodeBuddy CLI 登录信息在注入期间被 cbc 更新，已停止覆盖，请重试".to_string(),
            );
        }
    } else {
        // 文件原本不存在时同样不能盲写：cbc 可能刚好在这期间完成登录并写出了文件，
        // 覆盖它等于丢掉用户刚做的登录。
        let created = atomic_write::write_secret_string_atomic_if_absent(auth_file, &content)?;
        if !created {
            return Err(
                "CodeBuddy CLI 登录信息在注入期间被 cbc 写入，已停止覆盖，请重试".to_string(),
            );
        }
    }

    finish_logout_marker(auth_file, &marker_path, marker_hash, injected_hash, existing_text)?;

    let written = fs::read_to_string(auth_file)
        .map_err(|error| format!("校验 CodeBuddy CLI 登录信息失败: {error}"))?;
    let written_json: Value = serde_json::from_str(&written)
        .map_err(|error| format!("校验 CodeBuddy CLI 登录信息失败: {error}"))?;
    let written_token = written_json
        .get("auth")
        .and_then(|auth| auth.get("accessToken"))
        .and_then(Value::as_str);
    if written_token != Some(account.access_token.as_str()) {
        return Err(format!(
            "校验 CodeBuddy CLI 登录信息失败，未写入目标账号: {}",
            auth_file.display()
        ));
    }
    for key in ["account", "auth", "accounts"] {
        if written_json.get(key).is_none() {
            return Err(format!(
                "校验 CodeBuddy CLI 登录信息失败，缺少官方字段 {key}"
            ));
        }
    }

    Ok(())
}

fn finish_logout_marker(
    auth_file: &Path,
    marker_path: &Path,
    marker_hash: Option<[u8; 32]>,
    injected_hash: [u8; 32],
    previous_auth: Option<&str>,
) -> Result<(), String> {
    let cleanup = (|| {
        if let Some(hash) = marker_hash {
            atomic_write::remove_file_if_hash_matches(marker_path, hash)
                .map_err(|error| format!("清理 CodeBuddy CLI 登出标记失败: {error}"))?;
        }
        match fs::symlink_metadata(marker_path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("检查 CodeBuddy CLI 登出标记失败: {error}")),
            Ok(_) => Err("CodeBuddy CLI 登出标记在注入期间被更新".to_string()),
        }
    })();
    let Err(error) = cleanup else {
        return Ok(());
    };
    let restored = match previous_auth {
        Some(previous) => atomic_write::write_secret_string_atomic_if_hash_matches(
            auth_file, injected_hash, || Ok(previous.to_owned()),
        ),
        None => atomic_write::remove_file_if_hash_matches(auth_file, injected_hash),
    };
    match restored {
        Ok(true) => Err(format!("{error}；已恢复注入前的登录文件状态")),
        Ok(false) => Err(format!("{error}；登录文件已被其他程序更新，保留当前内容")),
        Err(restore_error) => Err(format!("{error}；登录文件可能已写入，恢复失败: {restore_error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "cockpit-codebuddy-cli-auth-{}-{}",
                std::process::id(),
                uuid::Uuid::new_v4()
            ));
            fs::create_dir_all(&dir).expect("创建临时目录");
            Self(dir)
        }

        fn auth_file(&self) -> PathBuf {
            self.0.join(CLI_AUTH_FILE_NAME)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn jwt_with_claims(claims: Value) -> String {
        let payload = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).expect("序列化 claims"));
        format!("header.{payload}.signature")
    }

    fn sample_account() -> CodebuddyAccount {
        serde_json::from_value(json!({
            "id": "codebuddy_cn_test",
            "email": String::new(),
            "uid": "u-42",
            "nickname": "test-user",
            "access_token": jwt_with_claims(json!({ "session_state": "sess-from-token" })),
            "refresh_token": jwt_with_claims(json!({ "exp": 1_800_000_000_i64 })),
            "token_type": "Bearer",
            "expires_at": 1_798_514_539_000_i64,
            "created_at": 0,
            "last_used": 0,
        }))
        .expect("valid test account")
    }

    #[test]
    fn payload_carries_only_the_three_official_keys() {
        let value: Value =
            serde_json::from_str(&build_cli_auth_json(&sample_account(), None)).expect("合法 JSON");
        let mut keys: Vec<&str> = value
            .as_object()
            .expect("顶层必须是对象")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, vec!["account", "accounts", "auth"]);
    }

    #[test]
    fn accounts_holds_only_the_injected_account_and_marks_it_logged_in() {
        let value: Value =
            serde_json::from_str(&build_cli_auth_json(&sample_account(), None)).expect("合法 JSON");
        let accounts = value["accounts"].as_array().expect("accounts 必须是数组");
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0]["uid"], json!("u-42"));
        assert_eq!(accounts[0]["lastLogin"], json!(true));
        assert_eq!(value["account"]["lastLogin"], json!(true));
    }

    #[test]
    fn session_state_and_refresh_expiry_come_from_the_tokens() {
        let value: Value =
            serde_json::from_str(&build_cli_auth_json(&sample_account(), None)).expect("合法 JSON");
        assert_eq!(value["auth"]["sessionState"], json!("sess-from-token"));
        assert_eq!(value["auth"]["refreshExpiresAt"], json!(1_800_000_000_000_i64));
        assert!(value["auth"]["refreshExpiresIn"].as_i64().unwrap() > 0);
    }

    #[test]
    fn session_state_prefers_the_imported_auth_raw_over_the_token_claim() {
        let mut account = sample_account();
        account.auth_raw = Some(json!({ "auth": { "sessionState": "sess-from-raw" } }));
        let value: Value =
            serde_json::from_str(&build_cli_auth_json(&account, None)).expect("合法 JSON");
        assert_eq!(value["auth"]["sessionState"], json!("sess-from-raw"));
    }

    #[test]
    fn session_state_reads_a_bare_auth_raw_object() {
        let mut account = sample_account();
        account.auth_raw = Some(json!({ "sessionState": "sess-from-bare-raw" }));
        let value: Value =
            serde_json::from_str(&build_cli_auth_json(&account, None)).expect("合法 JSON");
        assert_eq!(value["auth"]["sessionState"], json!("sess-from-bare-raw"));
    }

    #[test]
    fn domain_falls_back_to_codebuddy_cn_when_the_account_has_none() {
        let value: Value =
            serde_json::from_str(&build_cli_auth_json(&sample_account(), None)).expect("合法 JSON");
        assert_eq!(value["auth"]["domain"], json!("www.codebuddy.cn"));
    }

    #[test]
    fn international_fallback_domain_is_used_when_the_account_has_none() {
        let value: Value = serde_json::from_str(&build_cli_auth_json_with_default_domain(
            &sample_account(),
            None,
            DEFAULT_DOMAIN_INTERNATIONAL,
        ))
        .expect("合法 JSON");
        assert_eq!(value["auth"]["domain"], json!("www.codebuddy.ai"));
    }

    #[test]
    fn explicit_account_domain_wins_over_the_regional_fallback() {
        let mut account = sample_account();
        account.domain = Some("www.codebuddy.cn".to_string());
        let value: Value = serde_json::from_str(&build_cli_auth_json_with_default_domain(
            &account,
            None,
            DEFAULT_DOMAIN_INTERNATIONAL,
        ))
        .expect("合法 JSON");
        assert_eq!(value["auth"]["domain"], json!("www.codebuddy.cn"));
    }

    #[test]
    fn write_path_uses_the_regional_default_domain() {
        let temp = TestDir::new();
        let auth_file = temp.auth_file();
        write_account_to_auth_file_at_with_default_domain(
            &sample_account(),
            &auth_file,
            DEFAULT_DOMAIN_INTERNATIONAL,
        )
        .expect("写入登录态");
        let value: Value =
            serde_json::from_str(&fs::read_to_string(&auth_file).expect("读取登录态"))
                .expect("合法 JSON");
        assert_eq!(value["auth"]["domain"], json!("www.codebuddy.ai"));
    }

    #[test]
    fn existing_private_keys_survive_a_merge() {
        let existing = json!({
            "account": { "uid": "old" },
            "auth": { "scope": "openid profile" },
            "accounts": [],
            "craftSettings": { "keep": true },
        })
        .to_string();
        let value: Value = serde_json::from_str(&build_cli_auth_json(&sample_account(), Some(&existing)))
            .expect("合法 JSON");
        assert_eq!(value["auth"]["scope"], json!("openid profile"));
        assert_eq!(value["craftSettings"]["keep"], json!(true));
        assert_eq!(value["account"]["uid"], json!("u-42"));
    }

    #[test]
    fn write_creates_the_file_and_clears_the_logout_marker() {
        let temp = TestDir::new();
        let auth_file = temp.auth_file();
        fs::write(logout_marker_path(&auth_file), "logged-out").expect("写入登出标记");

        write_account_to_auth_file_at(&sample_account(), &auth_file).expect("写入应成功");

        assert!(auth_file.is_file());
        assert!(
            !logout_marker_path(&auth_file).exists(),
            "登出标记必须清掉，否则 cbc 不会恢复 session"
        );
        let written: Value =
            serde_json::from_str(&fs::read_to_string(&auth_file).expect("读回")).expect("合法 JSON");
        assert_eq!(written["account"]["uid"], json!("u-42"));
        assert!(
            !auth_file.with_extension("info.bak").exists(),
            "凭据文件不该留明文 .bak"
        );
    }

    #[test]
    fn write_refuses_to_overwrite_a_file_that_is_not_json() {
        let temp = TestDir::new();
        let auth_file = temp.auth_file();
        fs::write(&auth_file, "not json").expect("写入损坏内容");

        let error = write_account_to_auth_file_at(&sample_account(), &auth_file)
            .expect_err("损坏的既有内容必须中止");
        assert!(error.contains("不是有效 JSON"), "意外的错误信息: {error}");
        assert_eq!(
            fs::read_to_string(&auth_file).expect("读回"),
            "not json",
            "中止时不能改动原文件"
        );
    }

    #[test]
    fn stale_hash_writes_nothing() {
        let temp = TestDir::new();
        let auth_file = temp.auth_file();
        fs::write(&auth_file, "original").expect("写入原内容");

        let written = atomic_write::write_secret_string_atomic_if_hash_matches(
            &auth_file,
            [0u8; 32],
            || Ok("replaced".to_string()),
        )
        .expect("调用不应报错");

        assert!(!written, "哈希不匹配时不能写入");
        assert_eq!(fs::read_to_string(&auth_file).expect("读回"), "original");
    }

    #[test]
    fn update_while_preparing_the_replacement_keeps_the_newer_file() {
        let temp = TestDir::new();
        let auth_file = temp.auth_file();
        fs::write(&auth_file, "original").unwrap();
        let written = atomic_write::write_secret_string_atomic_if_hash_matches(
            &auth_file,
            Sha256::digest(b"original").into(),
            || {
                fs::write(&auth_file, "newer").unwrap();
                Ok("replacement".into())
            },
        )
        .unwrap();
        assert!(!written);
        assert_eq!(fs::read_to_string(&auth_file).unwrap(), "newer");
    }

    #[test]
    fn changed_logout_marker_restores_only_our_own_write() {
        let temp = TestDir::new();
        let auth_file = temp.auth_file();
        let marker = logout_marker_path(&auth_file);
        let marker_hash = Some(Sha256::digest(b"before").into());
        let injected_hash = Sha256::digest(b"ours").into();
        fs::write(&marker, "new marker").unwrap();

        fs::write(&auth_file, "ours").unwrap();
        let error = finish_logout_marker(&auth_file, &marker, marker_hash, injected_hash, Some("original"))
            .unwrap_err();
        assert!(error.contains("已恢复"));
        assert_eq!(fs::read_to_string(&auth_file).unwrap(), "original");
        assert_eq!(fs::read_to_string(&marker).unwrap(), "new marker");

        fs::write(&auth_file, "newer").unwrap();
        let error = finish_logout_marker(&auth_file, &marker, marker_hash, injected_hash, Some("original"))
            .unwrap_err();
        assert!(error.contains("保留当前内容"));
        assert_eq!(fs::read_to_string(&auth_file).unwrap(), "newer");
    }

    #[test]
    fn failed_logout_marker_read_leaves_auth_unchanged() {
        let temp = TestDir::new();
        let auth_file = temp.auth_file();
        fs::write(&auth_file, "{}").unwrap();
        fs::create_dir(logout_marker_path(&auth_file)).unwrap();
        let error = write_account_to_auth_file_at(&sample_account(), &auth_file).unwrap_err();
        assert!(error.contains("读取 CodeBuddy CLI 登出标记失败"));
        assert_eq!(fs::read_to_string(&auth_file).unwrap(), "{}");
    }

    #[test]
    fn refresh_expiry_never_borrows_the_previous_accounts_value() {
        let mut account = sample_account();
        // refresh token 读不出 exp：不能沿用既有文件里旧账号的值，否则 cbc 会误以为还能刷新。
        account.refresh_token = Some("not-a-jwt".to_string());
        let existing = json!({
            "account": { "uid": "old" },
            "auth": { "refreshExpiresAt": 1_700_000_000_000_i64 },
            "accounts": [],
        })
        .to_string();

        let value: Value = serde_json::from_str(&build_cli_auth_json(&account, Some(&existing)))
            .expect("合法 JSON");
        assert_eq!(
            value["auth"]["refreshExpiresAt"],
            json!(1_798_514_539_000_i64),
            "必须退回本账号 access token 的有效期"
        );
    }

    #[test]
    fn write_refuses_a_non_object_existing_payload() {
        let temp = TestDir::new();
        let auth_file = temp.auth_file();
        fs::write(&auth_file, "[1,2]").expect("写入数组内容");

        let error = write_account_to_auth_file_at(&sample_account(), &auth_file)
            .expect_err("非对象内容必须中止");
        assert!(error.contains("不是 JSON 对象"), "意外的错误信息: {error}");
        assert_eq!(fs::read_to_string(&auth_file).expect("读回"), "[1,2]");
    }

    #[test]
    fn write_refuses_an_account_without_an_access_token() {
        let temp = TestDir::new();
        let auth_file = temp.auth_file();
        let mut account = sample_account();
        account.access_token = "  ".to_string();

        let error =
            write_account_to_auth_file_at(&account, &auth_file).expect_err("空令牌必须中止");
        assert!(error.contains("缺少访问令牌"), "意外的错误信息: {error}");
        assert!(!auth_file.exists(), "中止时不应创建文件");
    }

    #[test]
    fn an_existing_file_is_never_overwritten_by_the_absent_branch() {
        let temp = TestDir::new();
        let auth_file = temp.auth_file();
        fs::write(&auth_file, "someone-else-wrote-this").expect("写入他人内容");

        let created = atomic_write::write_secret_string_atomic_if_absent(&auth_file, "mine")
            .expect("调用不应报错");

        assert!(!created, "文件已存在时不能写");
        assert_eq!(
            fs::read_to_string(&auth_file).expect("读回"),
            "someone-else-wrote-this"
        );
    }
}
