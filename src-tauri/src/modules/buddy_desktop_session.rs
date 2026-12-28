//! WorkBuddy and WorkBuddy Code CN both rotate the nested desktop session.
//! Older desktop versions may also leave a top-level copy of the previous login.
use serde_json::Value;

fn field<'a>(obj: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| {
        obj.get(key)?
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    })
}

pub(super) fn nested_access(obj: &Value) -> Option<&str> {
    field(obj.get("auth")?, &["accessToken", "access_token"])
}

pub(super) fn parse_local_access_token(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.trim()).filter(|s| !s.is_empty()).map(str::to_owned),
        Value::Array(arr) => arr.iter().find_map(parse_local_access_token),
        Value::Object(_) => nested_access(value)
            .or_else(|| field(value, &["token", "access_token", "accessToken"]))
            .map(str::to_owned)
            .or_else(|| {
                value
                    .get("session")
                    .or_else(|| value.get("data"))
                    .and_then(parse_local_access_token)
            }),
        _ => None,
    }
}

// Never pair a rotated access token with the previous login's refresh token,
// expiry or enterprise. Flat-only sessions still use their original fields.
pub(super) struct DesktopFields {
    pub uid: Option<String>,
    pub nickname: Option<String>,
    pub email: String,
    pub enterprise_id: Option<String>,
    pub enterprise_name: Option<String>,
    pub refresh_token: Option<String>,
    pub token_type: Option<String>,
    pub domain: Option<String>,
    pub expires_at: Option<i64>,
}

pub(super) fn fields(raw: Option<&Value>, token_uid: Option<String>) -> DesktopFields {
    let root = raw.unwrap_or(&Value::Null);
    let nested = nested_access(root).is_some()
        || (root["auth"].is_object()
            && field(root, &["token", "access_token", "accessToken"]).is_none());
    let auth = if nested { &root["auth"] } else { root };
    let account = root
        .get("account")
        .filter(|a| a.is_object())
        .unwrap_or(root);
    let identity = |keys: &[&str]| {
        if nested {
            field(account, keys)
        } else {
            field(root, keys).or_else(|| field(account, keys))
        }
        .map(str::to_owned)
    };
    let uid = identity(&["uid"])
        .or_else(|| field(&root["account"], &["id"]).map(str::to_owned))
        .or(token_uid);
    let nickname = identity(&["nickname", "name", "label"]);
    let email = identity(&["email"])
        .or_else(|| field(auth, &["email"]).map(str::to_owned))
        .or_else(|| nickname.clone())
        .or_else(|| uid.clone())
        .unwrap_or_else(|| "unknown".into());
    DesktopFields {
        uid,
        nickname,
        email,
        enterprise_id: identity(&["enterpriseId", "enterprise_id"]),
        enterprise_name: identity(&["enterpriseName", "enterprise_name"]),
        refresh_token: field(auth, &["refreshToken", "refresh_token"]).map(str::to_owned),
        token_type: Some(
            field(auth, &["tokenType", "token_type"])
                .unwrap_or("Bearer")
                .into(),
        ),
        domain: field(auth, &["domain"]).map(str::to_owned),
        expires_at: ["expiresAt", "expires_at"].iter().find_map(|key| {
            let v = auth.get(key)?;
            v.as_i64().or_else(|| v.as_str()?.trim().parse().ok())
        }),
    }
}

fn login_error() -> String {
    let locale = super::config::get_user_config().language;
    super::i18n::translate(&locale, "common.shared.oauth.retryLogin", &[])
}

fn login_code(body: &Value) -> Option<i64> {
    body.get("code")
        .and_then(Value::as_i64)
        .or_else(|| body.pointer("/response/data/code").and_then(Value::as_i64))
        .or_else(|| body.pointer("/response/code").and_then(Value::as_i64))
}

// Both desktop clients fetch the profile separately from auth/token. 12151
// means that the identity is not ready yet, even after a token was issued.
async fn poll_login_profile<F, Fut>(
    active: impl Fn() -> Result<(), String>,
    mut fetch: F,
) -> Result<Value, String>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<Value, String>>,
{
    loop {
        active()?;
        let body = fetch().await?;
        active()?;
        let code = login_code(&body);
        if code == Some(12151) {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            continue;
        }
        let profile = &body["data"];
        if code.is_some_and(|n| !matches!(n, 0 | 200))
            || profile.as_object().is_none_or(|fields| fields.is_empty())
        {
            super::logger::log_warn(&format!("[Buddy] Login profile unavailable: code={code:?}"));
            return Err(login_error());
        }
        return Ok(profile.clone());
    }
}

fn login_profile_request(
    client: &reqwest::Client,
    token: &str,
    domain: Option<&str>,
    state: &str,
    workbuddy: bool,
) -> reqwest::RequestBuilder {
    let (request, host) = if workbuddy {
        // WorkBuddy 5.13 uses the account scoped to this token, without a state query.
        let origin = super::workbuddy_oauth::WORKBUDDY_AUTH_ENDPOINT;
        (
            client
                .get(format!("{origin}/v2/plugin/account"))
                .header("X-No-Tenant-Id", "true"),
            "www.workbuddy.cn",
        )
    } else {
        (
            client
                .get("https://copilot.tencent.com/v2/plugin/login/account")
                .query(&[("state", state)]),
            "copilot.tencent.com",
        )
    };
    request
        .bearer_auth(token)
        .header("X-No-User-Id", "true")
        .header("X-No-Enterprise-Id", "true")
        .header("X-No-Department-Info", "true")
        .header(
            "X-Domain",
            domain
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(host),
        )
}

pub(super) async fn login_snapshot(
    client: &reqwest::Client,
    token: &str,
    domain: Option<&str>,
    auth: Value,
    state: &str,
    workbuddy: bool,
    active: impl Fn() -> Result<(), String>,
) -> Result<Value, String> {
    let profile = poll_login_profile(active, || async {
        let req = login_profile_request(client, token, domain, state, workbuddy);
        let response = req.send().await.map_err(|e| e.without_url().to_string())?;
        let status = response.status();
        let body = response
            .json::<Value>()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if !status.is_success() && login_code(&body) != Some(12151) {
            return Err(format!("{} (HTTP {})", login_error(), status.as_u16()));
        }
        Ok(body)
    })
    .await?;
    if workbuddy {
        return Ok(serde_json::json!({
            "auth": auth, "account": profile, "accounts": [&profile], "allAccounts": [&profile]
        }));
    }
    let domain = domain
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("copilot.tencent.com");
    let request = client
        .get("https://copilot.tencent.com/v2/plugin/accounts")
        .bearer_auth(token)
        .header("X-Domain", domain)
        .timeout(std::time::Duration::from_secs(5));
    let request = super::codebuddy_cn_oauth::with_enterprise_headers(
        request,
        field(&profile, &["enterpriseId", "enterprise_id"]),
    );
    let result = async {
        let response = request.send().await?.error_for_status()?;
        response.json::<Value>().await
    }
    .await;
    let accounts = match &result {
        Ok(body)
            if body["code"]
                .as_i64()
                .is_none_or(|code| matches!(code, 0 | 200)) =>
        {
            body.pointer("/data/accounts").and_then(Value::as_array)
        }
        _ => None,
    };
    if accounts.is_none() {
        super::logger::log_warn(
            "[Buddy] Account snapshot unavailable after OAuth, keeping the login profile",
        );
    }
    Ok(session_snapshot(auth, &profile, accounts))
}

fn session_snapshot(auth: Value, profile: &Value, accounts: Option<&Vec<Value>>) -> Value {
    let mut snapshot = serde_json::json!({"auth": auth, "account": profile});
    let Some(accounts) = accounts.filter(|rows| rows.iter().any(|row| same_profile(row, profile)))
    else {
        return snapshot;
    };
    // Prefer the exact edition. Never borrow profile details from an
    // ambiguous set of accounts sharing a UID and tenant.
    let mut matching = accounts.iter().filter(|row| {
        same_profile(row, profile)
            && row["pluginEnabled"] == true
            && field(profile, &["type"]).is_none_or(|kind| {
                field(row, &["type"]).is_some_and(|value| value.eq_ignore_ascii_case(kind))
            })
    });
    if let (Some(details), None) = (matching.next(), matching.next()) {
        if let (Some(current), Some(details)) =
            (snapshot["account"].as_object_mut(), details.as_object())
        {
            for (key, value) in details {
                if !matches!(
                    key.as_str(),
                    "uid" | "type" | "enterpriseId" | "enterprise_id"
                ) {
                    current.insert(key.clone(), value.clone());
                }
            }
        }
    }
    snapshot["accounts"] = Value::Array(
        accounts
            .iter()
            .filter(|row| row["pluginEnabled"] == true)
            .cloned()
            .collect(),
    );
    snapshot
}

pub(super) fn same_profile(row: &Value, target: &Value) -> bool {
    let uid = field(target, &["uid"]);
    uid.is_some()
        && field(row, &["uid"]) == uid
        && field(row, &["enterpriseId", "enterprise_id"])
            == field(target, &["enterpriseId", "enterprise_id"])
}

pub(super) fn profiles(raw: Option<&Value>, key: &str, target: &Value) -> Vec<Value> {
    let mut list = raw
        .and_then(|v| v.get(key))
        .and_then(Value::as_array)
        .filter(|rows| rows.iter().any(|row| same_profile(row, target)))
        .cloned()
        .unwrap_or_default();
    if key == "accounts" {
        list.retain(|row| row["pluginEnabled"] != false);
        if target["pluginEnabled"] == false {
            return list;
        }
    }
    let mut found = false;
    for row in &mut list {
        let same_edition = field(row, &["type"])
            .zip(field(target, &["type"]))
            .is_none_or(|(a, b)| a.eq_ignore_ascii_case(b));
        if !found && same_profile(row, target) && same_edition {
            if let (Some(row), Some(current)) = (row.as_object_mut(), target.as_object()) {
                row.extend(current.clone());
                row.insert("lastLogin".into(), Value::Bool(true));
                found = true;
            }
        } else if let Some(row) = row.as_object_mut() {
            row.insert("lastLogin".into(), Value::Bool(false));
        }
    }
    if !found {
        list.push(target.clone());
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test(start_paused = true)]
    async fn account_pending_polls_the_profile_only_and_stops_on_cancel() {
        let mut replies = [
            json!({"code":12151}),
            json!({"response":{"data":{"code":12151}}}),
            json!({"code":0,"data":{"uid":"owner","nickname":"Ready"}}),
        ]
        .into_iter();
        let start = tokio::time::Instant::now();
        let profile = poll_login_profile(
            || Ok(()),
            || std::future::ready(Ok(replies.next().unwrap())),
        )
        .await
        .unwrap();
        assert_eq!(profile["uid"], "owner");
        assert_eq!(start.elapsed(), std::time::Duration::from_secs(2));
        let no_email = poll_login_profile(
            || Ok(()),
            || std::future::ready(Ok(json!({"data":{"id":"legacy","nickname":"Personal"}}))),
        )
        .await
        .unwrap();
        assert_eq!(no_email["id"], "legacy");

        let active = std::cell::Cell::new(true);
        let late = poll_login_profile(
            || {
                active
                    .get()
                    .then_some(())
                    .ok_or_else(|| "cancelled".to_string())
            },
            || {
                active.set(false);
                std::future::ready(Ok(json!({"data":{"uid":"other"}})))
            },
        )
        .await;
        assert_eq!(late.unwrap_err(), "cancelled");
    }

    #[tokio::test(start_paused = true)]
    async fn empty_account_and_non_pending_errors_never_create_a_session() {
        for reply in [json!({"code":12153}), json!({"code":0,"data":{}})] {
            let mut calls = 0;
            let result = poll_login_profile(
                || Ok(()),
                || {
                    calls += 1;
                    assert_eq!(calls, 1);
                    std::future::ready(Ok(reply.clone()))
                },
            )
            .await;
            assert!(result.is_err());
        }
    }

    #[test]
    fn desktop_login_selects_account_by_token_only_for_workbuddy() {
        let client = reqwest::Client::new();
        let request = |wb| {
            login_profile_request(&client, "token", None, "test", wb)
                .build()
                .unwrap()
        };
        let wb = request(true);
        assert_eq!(
            wb.url().as_str(),
            "https://www.workbuddy.cn/v2/plugin/account"
        );
        assert_eq!(wb.headers()["X-Domain"], "www.workbuddy.cn");
        assert_eq!(wb.headers()["X-No-Tenant-Id"], "true");
        assert_eq!(wb.headers()["Authorization"], "Bearer token");
        let cn = request(false);
        assert_eq!(
            cn.url().as_str(),
            "https://copilot.tencent.com/v2/plugin/login/account?state=test"
        );
        assert!(!cn.headers().contains_key("X-No-Tenant-Id"));
    }

    #[test]
    fn login_snapshot_keeps_the_selected_edition_and_enriches_only_a_unique_match() {
        let profile = json!({"uid":"u","type":"Personal","nickname":"original"});
        let personal =
            json!({"uid":"u","type":"personal","nickname":"current","pluginEnabled":true});
        let team = json!({"uid":"u","type":"team","enterpriseId":"t","lastLogin":true});
        let data = session_snapshot(json!({}), &profile, Some(&vec![team, personal.clone()]));
        assert_eq!(data["account"]["nickname"], "current");
        assert_eq!(data["account"]["type"], "Personal");
        assert_eq!(data["accounts"], json!([personal]));
        let ambiguous =
            session_snapshot(json!({}), &profile, Some(&vec![personal.clone(), personal]));
        assert_eq!(ambiguous["account"]["nickname"], "original");
    }

    #[test]
    fn snapshot_does_not_select_another_tenant_or_resurrect_disabled_profiles() {
        let current = json!({"uid":"a","enterpriseId":"team","pluginEnabled":true});
        let other = json!({"uid":"a","enterpriseId":"other","pluginEnabled":false});
        let snapshot = session_snapshot(
            json!({}),
            &current,
            Some(&vec![other.clone(), current.clone()]),
        );
        assert_eq!(snapshot["accounts"], json!([current]));
        assert!(snapshot.get("allAccounts").is_none());
        let disabled = json!({"uid":"a","enterpriseId":"other","pluginEnabled":false});
        assert!(profiles(Some(&snapshot), "accounts", &disabled).is_empty());

        let missing = session_snapshot(json!({}), &current, Some(&vec![other]));
        assert!(missing.get("accounts").is_none());
        assert_eq!(
            profiles(Some(&missing), "accounts", &current),
            vec![current]
        );
    }

    #[test]
    fn desktop_fields_do_not_splice_in_a_previous_refresh_token() {
        let raw = json!({"token":"old","refreshToken":"wrong","expiresAt":123,
            "enterpriseId":"old","auth":{"accessToken":"new"},"account":{"uid":"personal"}});
        let selected = fields(Some(&raw), None);
        assert!(selected.refresh_token.is_none() && selected.expires_at.is_none());
        assert!(selected.enterprise_id.is_none());
        let flat =
            json!({"access_token":"legacy","refresh_token":"valid","expires_at":"123","uid":"old"});
        assert_eq!(parse_local_access_token(&flat).as_deref(), Some("legacy"));
        assert_eq!(
            fields(Some(&flat), None).refresh_token.as_deref(),
            Some("valid")
        );
    }
}
