//! CodeBuddy 扩展会话契约层：VSCode 插件与 JetBrains 插件共用的
//! secret key 常量与完整 session JSON 构造（带 merge 语义）。
//!
//! 与 CodeBuddy CN 桌面 IDE（codebuddy_cn_instance::build_session_json，
//! 顶层 id=Tencent-Cloud.genie-ide-cn）不同：扩展插件的载荷顶层 id 是
//! Tencent-Cloud.coding-copilot，且写入必须 merge 既有 secret（保留扩展私有字段）。

use serde_json::{json, Map, Value};

use crate::models::codebuddy::CodebuddyAccount;

/// VS Code / JetBrains 扩展的 marketplace 扩展 id（secret key 的 extensionId 字段）。
pub const EXT_SECRET_EXTENSION_ID: &str = "tencent-cloud.coding-copilot";
/// VS Code / JetBrains 扩展的 secret key（与 CodeBuddy CN 桌面 IDE 的
/// planning-genie.new.accessTokencn 不同）。
pub const EXT_SECRET_KEY: &str = "Tencent-Cloud.coding-copilot.new.accessToken";
/// 载荷顶层 id。
pub const EXT_PAYLOAD_ID: &str = "Tencent-Cloud.coding-copilot";

/// 构造完整的 secret 存储 item key（VSCode 扩展格式）。
pub fn ext_secret_storage_item_key() -> String {
    format!(
        r#"secret://{{"extensionId":"{}","key":"{}"}}"#,
        EXT_SECRET_EXTENSION_ID, EXT_SECRET_KEY
    )
}

/// 从账号库记录构造官方 account 字段（对齐 workbuddy-switch auth_file::build_account_obj）。
pub fn build_account_obj(account: &CodebuddyAccount) -> Value {
    let mut obj: Map<String, Value> = Map::new();
    if let Some(Value::Object(m)) = &account.profile_raw {
        obj.extend(m.clone());
    }
    obj.insert("uid".to_string(), json!(account.uid.clone().unwrap_or_default()));
    obj.insert(
        "nickname".to_string(),
        json!(account.nickname.clone().unwrap_or_default()),
    );
    // email 用 nickname 兜底：插件用 email 做账号展示，
    // 导入账号的 email 常为空（profile_raw 里甚至是 null），会让界面显示空白。
    // 这里直接覆盖，不依赖 setdefault（键已存在且为 null 时 setdefault 不会动）。
    let email = if account.email.trim().is_empty() {
        account
            .nickname
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_default()
    } else {
        account.email.clone()
    };
    obj.insert("email".to_string(), json!(email));
    setdefault(&mut obj, "type", json!("personal"));
    setdefault(&mut obj, "accountType", json!(""));
    setdefault(&mut obj, "idp", json!(""));
    setdefault(&mut obj, "oneidAccountId", json!(""));
    setdefault(&mut obj, "areaInfoComplete", json!(false));
    setdefault(&mut obj, "isCurrentOneIdEnterprise", json!(false));
    setdefault(&mut obj, "isCurrentOneIdPersonal", json!(false));
    setdefault(&mut obj, "isFirstLogin", json!(false));
    setdefault(&mut obj, "isCreator", json!(false));
    setdefault(&mut obj, "isAdmin", json!(false));
    setdefault(&mut obj, "uin", json!(""));
    setdefault(&mut obj, "phoneNumber", json!(""));
    setdefault(&mut obj, "lastLogin", json!(true));
    setdefault(&mut obj, "pluginEnabled", json!(true));
    setdefault(
        &mut obj,
        "deployStatus",
        json!({"statusCode": 0, "statusMsg": "", "detailMsg": ""}),
    );
    setdefault(
        &mut obj,
        "sso",
        json!({"domain": "", "domainModifiedTimes": 0}),
    );
    Value::Object(obj)
}

/// 构造完整扩展会话 JSON（merge 语义）。
///
/// 以既有 secret 为底（保留 accounts[] / auth 的扩展私有字段），仅覆盖账号身份相关键；
/// 无既有 secret（未登录）时退化为新建完整载荷。
pub fn build_ext_session_json(account: &CodebuddyAccount, existing: Option<&str>) -> String {
    let uid = account.uid.clone().unwrap_or_default();
    let domain = account.domain.clone().unwrap_or_else(|| "www.codebuddy.cn".to_string());
    let refresh_token = account.refresh_token.clone().unwrap_or_default();
    let access_token = account.access_token.clone();
    let token_type = account.token_type.clone().unwrap_or_else(|| "Bearer".to_string());
    let expires_at = account.expires_at.unwrap_or(0);

    // merge 既有载荷：解析失败意味着扩展私有字段（craftSettings / auth 扩展键 /
    // 其他已登录账号）会丢失，必须留痕而不是静默重建。
    let mut root: Map<String, Value> = match existing {
        Some(raw) => match serde_json::from_str::<Value>(raw) {
            Ok(Value::Object(map)) => map,
            Ok(_) => {
                crate::modules::logger::log_warn(
                    "[CodeBuddy Ext Session] 既有 secret 不是 JSON 对象，按新载荷重建（扩展私有字段将丢失）",
                );
                Map::new()
            }
            Err(error) => {
                crate::modules::logger::log_warn(&format!(
                    "[CodeBuddy Ext Session] 既有 secret 解析失败，按新载荷重建（扩展私有字段将丢失）: {error}"
                ));
                Map::new()
            }
        },
        None => Map::new(),
    };

    let mut account_obj = build_account_obj(account);
    if let Some(map) = account_obj.as_object_mut() {
        map.insert("lastLogin".to_string(), json!(true));
    }

    // auth merge：保留扩展私有键（scope/sessionState/notBeforePolicy 等）。
    let mut auth: Map<String, Value> = root
        .get("auth")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    auth.insert("accessToken".to_string(), json!(access_token));
    auth.insert("refreshToken".to_string(), json!(refresh_token));
    auth.insert("tokenType".to_string(), json!(token_type));
    auth.insert("domain".to_string(), json!(domain));
    auth.insert("expiresAt".to_string(), json!(expires_at));
    // expiresIn 语义是相对剩余秒数（不是绝对时间戳）：expires_at 是毫秒绝对时刻。
    let expires_in_secs = if expires_at > 0 {
        ((expires_at - chrono::Utc::now().timestamp_millis()) / 1000).max(0)
    } else {
        0
    };
    auth.insert("expiresIn".to_string(), json!(expires_in_secs));
    auth.insert("refreshExpiresIn".to_string(), json!(0));
    if !auth.contains_key("refreshExpiresAt") {
        auth.insert("refreshExpiresAt".to_string(), json!(0));
    }
    auth.insert(
        "lastRefreshTime".to_string(),
        json!(chrono::Utc::now().timestamp_millis()),
    );

    root.insert("id".to_string(), json!(EXT_PAYLOAD_ID));
    root.insert("token".to_string(), json!(access_token));
    root.insert("refreshToken".to_string(), json!(refresh_token));
    root.insert("expiresAt".to_string(), json!(expires_at));
    root.insert("domain".to_string(), json!(domain));
    root.insert("accessToken".to_string(), json!(format!("{uid}+{access_token}")));
    root.insert("converted".to_string(), json!(true));
    root.insert("account".to_string(), account_obj.clone());
    root.insert("auth".to_string(), Value::Object(auth));

    // accounts[] 用**替换**语义，只留注入的这个账号。
    //
    // 插件的「切换账号」只是个按钮，背后没有可用的切换入口（实测点击无效），
    // 所以 accounts[] 里保留历史账号只会制造两个问题：
    //   1. 「当前使用」可能标到没有 token 的旧账号上（单份 auth.accessToken）
    //   2. 列表出现点不动的幽灵条目
    // 账号里其他私有字段（craftSettings、auth 扩展键）仍在 root/auth 层原样保留。
    let mut current = account_obj.clone();
    if let Some(map) = current.as_object_mut() {
        map.insert("lastLogin".to_string(), json!(true));
    }
    root.insert("account".to_string(), current.clone());
    root.insert("accounts".to_string(), json!([current]));

    Value::Object(root).to_string()
}

fn setdefault(map: &mut Map<String, Value>, key: &str, value: Value) {
    if !map.contains_key(key) {
        map.insert(key.to_string(), value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_account() -> CodebuddyAccount {
        CodebuddyAccount {
            id: "codebuddy_cn_test".to_string(),
            email: String::new(),
            uid: Some("u-42".to_string()),
            nickname: Some("test-user".to_string()),
            enterprise_id: None,
            enterprise_name: None,
            tags: None,
            access_token: "tok-abc".to_string(),
            refresh_token: Some("rt-abc".to_string()),
            token_type: Some("Bearer".to_string()),
            expires_at: Some(1798514539000),
            domain: Some("www.codebuddy.cn".to_string()),
            plan_type: None,
            dosage_notify_code: None,
            dosage_notify_zh: None,
            dosage_notify_en: None,
            payment_type: None,
            quota_raw: None,
            auth_raw: None,
            profile_raw: None,
            usage_raw: None,
            status: None,
            status_reason: None,
            last_checkin_time: None,
            checkin_streak: 0,
            checkin_rewards: None,
            quota_query_last_error: None,
            quota_query_last_error_at: None,
            usage_updated_at: None,
            created_at: 0,
            last_used: 0,
        }
    }

    #[test]
    fn builds_new_session_when_no_existing() {
        let s = build_ext_session_json(&sample_account(), None);
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["id"], "Tencent-Cloud.coding-copilot");
        assert_eq!(v["accessToken"], "u-42+tok-abc");
        assert_eq!(v["token"], "tok-abc");
        assert_eq!(v["auth"]["accessToken"], "tok-abc");
        assert_eq!(v["converted"], true);
        assert_eq!(v["accounts"][0]["uid"], "u-42");
    }

    #[test]
    fn replaces_account_list_but_preserves_private_fields() {
        let existing = r#"{"accounts":[{"uid":"old","lastLogin":true}],"id":"Tencent-Cloud.coding-copilot","craftSettings":{"x":1},"converted":true,"auth":{"accessToken":"tok-old","scope":"all","sessionState":"logged_in","notBeforePolicy":0,"refreshExpiresAt":111,"expiresIn":5184000}}"#;
        let s = build_ext_session_json(&sample_account(), Some(existing));
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["accessToken"], "u-42+tok-abc");
        assert_eq!(v["auth"]["accessToken"], "tok-abc");
        // 扩展私有字段保留
        assert_eq!(v["craftSettings"]["x"], 1);
        assert_eq!(v["auth"]["scope"], "all");
        assert_eq!(v["auth"]["sessionState"], "logged_in");
        assert_eq!(v["auth"]["notBeforePolicy"], 0);
        // accounts[] 用替换语义：只留注入的账号。
        // 插件的「切换账号」没有可用入口（实测点击无效），保留旧账号只会让
        // 「当前使用」标到没有 token 的条目上，并出现点不动的幽灵条目。
        assert_eq!(v["accounts"].as_array().unwrap().len(), 1);
        assert_eq!(v["accounts"][0]["uid"], "u-42");
        assert_eq!(v["accounts"][0]["lastLogin"], true);
        assert_eq!(v["account"]["uid"], "u-42");
    }
    #[test]
    fn secret_storage_item_key_matches_extension_contract() {
        // VS Code 扩展读取的唯一定位键；格式漂移会导致「注入成功但插件未登录」。
        assert_eq!(
            ext_secret_storage_item_key(),
            r#"secret://{"extensionId":"tencent-cloud.coding-copilot","key":"Tencent-Cloud.coding-copilot.new.accessToken"}"#
        );
        assert_eq!(EXT_SECRET_EXTENSION_ID, "tencent-cloud.coding-copilot");
        assert_eq!(EXT_SECRET_KEY, "Tencent-Cloud.coding-copilot.new.accessToken");
        assert_eq!(EXT_PAYLOAD_ID, "Tencent-Cloud.coding-copilot");
    }

    #[test]
    fn expires_in_is_relative_seconds_while_expires_at_is_absolute_ms() {
        let account = sample_account(); // expires_at = 1798514539000
        let expires_at_ms = 1798514539000i64;
        let s = build_ext_session_json(&account, None);
        let v: Value = serde_json::from_str(&s).unwrap();

        // expiresAt 三层都应是同一个毫秒绝对时刻
        assert_eq!(v["expiresAt"], expires_at_ms);
        assert_eq!(v["auth"]["expiresAt"], expires_at_ms);

        // expiresIn 是「相对剩余秒数」，必须远小于绝对时间戳（回归锁）
        let expires_in = v["auth"]["expiresIn"].as_i64().expect("expiresIn 应为整数");
        assert_ne!(expires_in, expires_at_ms, "expiresIn 不应是绝对时间戳");
        let expected = ((expires_at_ms - chrono::Utc::now().timestamp_millis()) / 1000).max(0);
        assert!(
            (expires_in - expected).abs() <= 60,
            "expiresIn≈剩余秒数，实际 {} vs 期望 {}",
            expires_in,
            expected
        );
        assert!(expires_in < 400 * 24 * 3600, "剩余秒数应在合理范围内");
        // refresh 语义成对：refreshExpiresIn 恒 0，refreshExpiresAt 未被覆盖时补 0
        assert_eq!(v["auth"]["refreshExpiresIn"], 0);
        assert_eq!(v["auth"]["refreshExpiresAt"], 0);
    }

    #[test]
    fn expires_in_is_zero_when_expiry_missing_or_past() {
        let mut account = sample_account();
        account.expires_at = None;
        let v: Value = serde_json::from_str(&build_ext_session_json(&account, None)).unwrap();
        assert_eq!(v["auth"]["expiresIn"], 0);
        assert_eq!(v["auth"]["expiresAt"], 0);

        let mut past = sample_account();
        past.expires_at = Some(1_000); // 远过去
        let vp: Value = serde_json::from_str(&build_ext_session_json(&past, None)).unwrap();
        assert_eq!(vp["auth"]["expiresIn"], 0, "过期时间应夹到 0，不能为负");
    }
    #[test]
    fn account_obj_fills_email_from_nickname_when_empty() {
        // 回归锁：导入账号 email 为空时，写入的 email 不能是空串/null，
        // 否则插件界面账号名为空白。
        let mut account = sample_account();
        account.email = String::new();
        account.nickname = Some("test-account".to_string());
        account.profile_raw = Some(serde_json::json!({ "email": null }));

        let obj = build_account_obj(&account);
        assert_eq!(obj["email"], "test-account");
    }

    #[test]
    fn account_obj_keeps_real_email() {
        let mut account = sample_account();
        account.email = "user@example.com".to_string();
        account.nickname = Some("nick".to_string());

        let obj = build_account_obj(&account);
        assert_eq!(obj["email"], "user@example.com");
    }
    #[test]
    fn top_level_account_matches_last_login_entry() {
        // 回归锁：merge 后顶层 account 必须是 accounts[] 里 lastLogin=true 的那条。
        // 两者不一致会让插件「切换账号」列表出现无法切换的条目。
        let existing = r#"{"id":"Tencent-Cloud.coding-copilot","converted":true,"accounts":[{"uid":"other-uid","nickname":"other"}],"account":{"uid":"other-uid","nickname":"other"},"auth":{"accessToken":"old","refreshToken":"rt-old"}}"#;
        let s = build_ext_session_json(&sample_account(), Some(existing));
        let v: Value = serde_json::from_str(&s).unwrap();

        let last_login = v["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["lastLogin"] == true)
            .expect("应有一条 lastLogin=true");
        assert_eq!(v["account"]["uid"], last_login["uid"]);
        assert_eq!(v["account"]["uid"], "u-42");
        assert_eq!(last_login["uid"], "u-42");
    }
}