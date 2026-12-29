use super::*;
use std::sync::LazyLock;
use std::time::Instant;
use tokio::sync::watch;

const DAY: i64 = 86_400_000;
const COOLDOWN: i64 = 30_000;

fn auth(raw: &Value) -> &Value {
    raw.get("auth").unwrap_or(raw)
}

pub(crate) fn millis(value: i64) -> i64 {
    if (1..100_000_000_000).contains(&value) {
        value * 1000
    } else {
        value
    }
}

pub(super) fn last_refresh(raw: Option<&Value>) -> Option<i64> {
    let data = auth(raw?);
    json_object_i64_field(data.as_object()?, &["lastRefreshTime"])
        .filter(|v| *v > 0)
        .map(millis)
}

pub(crate) fn due(account: &WorkbuddyAccount, now: i64) -> bool {
    if account
        .refresh_token
        .as_deref()
        .is_none_or(|s| s.trim().is_empty())
    {
        return false;
    }
    let expiry = account.expires_at.map(millis);
    let Some(last) = last_refresh(account.auth_raw.as_ref()) else {
        // Older imports may only have an absolute expiry. Do not rotate a
        // healthy session on every quota lookup just to establish a baseline.
        return expiry.is_none_or(|end| end <= now + 900_000);
    };
    let age = now.saturating_sub(last);
    if (0..COOLDOWN).contains(&age) {
        return false;
    }
    if expiry.is_some_and(|end| end <= now) {
        return true;
    }
    // Stable per-account jitter keeps the desktop cadence across scans.
    let jitter = u32::from_le_bytes(
        Sha256::digest(account.id.as_bytes())[..4]
            .try_into()
            .unwrap(),
    ) as i64;
    let interval = if expiry.is_some_and(|end| end < now + DAY) {
        300_000 + jitter % 60_000
    } else {
        DAY - 300_000 + jitter % 600_000
    };
    age >= interval
}

fn newer_client_session(account: &WorkbuddyAccount, local: &WorkbuddyOAuthCompletePayload) -> bool {
    if !matches_reauthorization_target(account, local)
        || local.access_token.trim().is_empty()
        || local
            .refresh_token
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
        || (account.access_token == local.access_token
            && account.refresh_token == local.refresh_token)
    {
        return false;
    }
    let old = account.expires_at.map(millis);
    let new = local.expires_at.map(millis);
    match (
        last_refresh(account.auth_raw.as_ref()),
        last_refresh(local.auth_raw.as_ref()),
    ) {
        (Some(a), Some(b)) => {
            b > a && (new >= old || new.is_some_and(|end| end > chrono::Utc::now().timestamp_millis()))
        }
        _ => new.is_some() && new > old,
    }
}

pub(super) fn same_credentials(a: &WorkbuddyAccount, b: &WorkbuddyAccount) -> bool {
    a.access_token == b.access_token
        && a.refresh_token == b.refresh_token
        && a.uid == b.uid
        && a.enterprise_id == b.enterprise_id
        && a.expires_at == b.expires_at
        && last_refresh(a.auth_raw.as_ref()) == last_refresh(b.auth_raw.as_ref())
}

fn set_tokens(account: &mut WorkbuddyAccount, data: &Value, now: i64) -> Result<(), String> {
    let string = |a: &str, b: &str| {
        data.get(a)
            .or_else(|| data.get(b))
            .and_then(Value::as_str)
            .filter(|v| !v.trim().is_empty())
            .map(str::to_owned)
    };
    account.access_token = string("accessToken", "access_token")
        .ok_or("WorkBuddy refresh response missing accessToken")?;
    let rotated = string("refreshToken", "refresh_token");
    let changed = rotated.is_some() && rotated != account.refresh_token;
    if let Some(token) = rotated {
        account.refresh_token = Some(token);
    }
    if let Some(domain) = data
        .get("domain")
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty())
    {
        account.domain = Some(domain.to_owned());
    }
    if let Some(kind) = string("tokenType", "token_type") {
        account.token_type = Some(kind);
    }
    account.expires_at = workbuddy_oauth::token_expiry_at(data);
    let raw = account
        .auth_raw
        .get_or_insert_with(|| serde_json::json!({}));
    if !raw.is_object() {
        *raw = serde_json::json!({});
    }
    let nested = raw.get("auth").is_some_and(Value::is_object);
    let target = if nested { &mut raw["auth"] } else { &mut *raw };
    let map = target.as_object_mut().unwrap();
    for key in [
        "access_token",
        "refresh_token",
        "expires_at",
        "expires_in",
        "expiresAt",
        "expiresIn",
    ] {
        map.remove(key);
    }
    map.insert(
        "accessToken".into(),
        Value::String(account.access_token.clone()),
    );
    map.insert(
        "refreshToken".into(),
        Value::from(account.refresh_token.clone()),
    );
    map.insert("lastRefreshTime".into(), Value::from(now));
    if let Some(end) = account.expires_at {
        map.insert("expiresAt".into(), Value::from(end));
        map.insert("expiresIn".into(), Value::from(seconds_until_ms(end, now)));
    }
    if changed {
        for key in [
            "refreshExpiresAt",
            "refreshExpiresIn",
            "refresh_expires_at",
            "refresh_expires_in",
        ] {
            map.remove(key);
        }
    }
    if let Some(end) = workbuddy_oauth::refresh_expiry_at(data, now) {
        map.insert("refreshExpiresAt".into(), Value::from(end));
        map.insert(
            "refreshExpiresIn".into(),
            Value::from(seconds_until_ms(end, now)),
        );
    }
    if nested {
        for (key, field) in [
            ("accessToken", "accessToken"),
            ("access_token", "accessToken"),
            ("token", "accessToken"),
            ("refreshToken", "refreshToken"),
            ("refresh_token", "refreshToken"),
            ("expiresAt", "expiresAt"),
            ("expires_at", "expiresAt"),
            ("expiresIn", "expiresIn"),
            ("refreshExpiresIn", "refreshExpiresIn"),
            ("lastRefreshTime", "lastRefreshTime"),
            ("refreshExpiresAt", "refreshExpiresAt"),
        ] {
            if raw.get(key).is_some() {
                raw[key] = raw["auth"][field].clone();
            }
        }
    }
    Ok(())
}

// Persist a rotation before any profile or quota I/O. The provider index
// contains no token fields. A later login or deletion wins over this request.
fn store_tokens(
    before: &WorkbuddyAccount,
    next: WorkbuddyAccount,
    sync: bool,
) -> Result<WorkbuddyAccount, String> {
    let saved = {
        let _guard = WORKBUDDY_ACCOUNT_INDEX_LOCK
            .lock()
            .map_err(|e| e.to_string())?;
        let _writer = index_store()?.lock_writes()?;
        let mut current = load_account(&before.id).ok_or("账号不存在")?;
        if !same_credentials(before, &current) {
            return Ok(current);
        }
        current.access_token = next.access_token;
        current.refresh_token = next.refresh_token;
        current.expires_at = next.expires_at;
        current.domain = next.domain;
        current.token_type = next.token_type;
        current.auth_raw = next.auth_raw;
        if current.quota_query_last_error.as_deref() == Some(workbuddy_oauth::REAUTH_REQUIRED) {
            current.quota_query_last_error = None;
            current.quota_query_last_error_at = None;
        }
        save_account_file(&current)?;
        current
    };
    if before.access_token != saved.access_token {
        crate::modules::t3code_provider_bindings::schedule_workbuddy_sync();
    }
    if sync {
        if workbuddy_auth_file(None)
            .and_then(|path| write_auth_if_current(&saved, &path, Some(before)))
            .is_err()
        {
            logger::log_warn("[WorkBuddy] stage=desktop_sync result=write_failed");
        }
    }
    Ok(saved)
}

fn desktop_owns_session(
    account: &WorkbuddyAccount,
    local: &WorkbuddyOAuthCompletePayload,
    running: impl FnOnce() -> bool,
) -> bool {
    if !matches_reauthorization_target(account, local)
        || local.refresh_token.as_deref().is_none_or(|token| token.trim().is_empty())
    {
        return false;
    }
    // The official app cannot maintain a separate, newer OAuth session that
    // exists only in Cockpit. Keep the desktop as owner for shared credentials
    // and when rotation order cannot be established.
    let stored_is_newer = last_refresh(account.auth_raw.as_ref())
        .zip(last_refresh(local.auth_raw.as_ref()))
        .is_some_and(|(stored, desktop)| stored > desktop);
    let separate = account.access_token != local.access_token
        && account.refresh_token.as_deref().is_some_and(|token| !token.trim().is_empty())
        && account.refresh_token != local.refresh_token;
    !(stored_is_newer && separate) && running()
}

// Called on the keeper's bounded blocking worker. A desktop-owned session is
// neither a failed attempt nor a reason to consume the per-cycle renewal budget.
pub(crate) fn keeper_accounts() -> Result<(Vec<WorkbuddyAccount>, bool), String> {
    let mut accounts = list_accounts_checked()?;
    if accounts.is_empty() {
        return Ok((accounts, false));
    }
    let local = match import_payload_from_local_prepared() {
        Ok(Some(local)) => local,
        Ok(None) => return Ok((accounts, false)),
        Err(_) => {
            logger::log_warn("[WorkBuddy] 无法核对默认客户端，保活时将按账号重新核对");
            return Ok((accounts, false));
        }
    };
    let Some(position) = accounts
        .iter()
        .position(|a| matches_reauthorization_target(a, &local))
    else {
        return Ok((accounts, false));
    };
    let account = &accounts[position];
    let owned = desktop_owns_session(account, &local, || {
        crate::modules::process::workbuddy_desktop_is_running()
    });
    let mut changed = false;
    if newer_client_session(account, &local) {
        match adopt(account, local) {
            Ok(saved) => {
                changed = !same_credentials(account, &saved);
                accounts[position] = saved;
            }
            Err(_) => logger::log_warn("[WorkBuddy] 无法保存默认客户端更新的授权"),
        }
    }
    if owned {
        accounts.remove(position);
    }
    Ok((accounts, changed))
}

pub(crate) fn current_for_acp(id: &str) -> Option<WorkbuddyAccount> {
    let account = load_account(id).filter(|a| a.id == id)?;
    match import_payload_from_local() {
        Ok(Some(local)) if newer_client_session(&account, &local) => adopt(&account, local)
            .map_err(|_| logger::log_warn("[WorkBuddy] 无法保存客户端更新的授权"))
            .ok(),
        _ => Some(account),
    }
}

fn reconcile(before: WorkbuddyAccount) -> Result<(WorkbuddyAccount, bool), String> {
    let local = match import_payload_from_local_prepared() {
        Ok(Some(local)) => local,
        Ok(None) => return Ok((before, false)),
        Err(_) => {
            logger::log_warn("[WorkBuddy] stage=desktop_sync result=read_failed");
            return Ok((before, false));
        }
    };
    if newer_client_session(&before, &local) {
        return adopt(&before, local).map(|saved| (saved, false));
    }
    let owned = desktop_owns_session(&before, &local, || {
        crate::modules::process::workbuddy_desktop_is_running()
    });
    Ok((before, owned))
}

// Only look up the existing UID in this tenant. Never import a previously
// unknown desktop account or use the logout marker as a login source.
pub(crate) fn preserve_before_switch(local: &WorkbuddyOAuthCompletePayload) -> Result<(), String> {
    let Some(uid) = local.uid.as_deref().filter(|v| !v.trim().is_empty()) else { return Ok(()) };
    let identity = crate::modules::provider_identity::identity(
        "workbuddy", Some(uid), "", local.enterprise_id.as_deref(),
    );
    let rows = crate::modules::provider_identity::matching_index(
        &index_store()?, &identity, "", load_account_index_checked,
    )?;
    let mut owners = rows.accounts.iter().filter(|row| {
        row.query_identity.as_ref().is_some_and(|key| {
            key.subject == identity.subject && key.tenant == identity.tenant
        })
    });
    let Some(row) = owners.next() else { return Ok(()) };
    if owners.next().is_some() { return Ok(()) }
    if let Some(account) = load_account(&row.id) {
        if newer_client_session(&account, local) {
            adopt(&account, local.clone())?;
        }
    }
    Ok(())
}

fn adopt(
    before: &WorkbuddyAccount,
    local: WorkbuddyOAuthCompletePayload,
) -> Result<WorkbuddyAccount, String> {
    let mut next = before.clone();
    next.access_token = local.access_token;
    next.refresh_token = local.refresh_token;
    next.expires_at = local.expires_at.map(millis);
    next.auth_raw = local.auth_raw;
    next.token_type = local.token_type;
    next.domain = local.domain;
    let saved = store_tokens(before, next, false)?;
    if !same_credentials(before, &saved) {
        logger::log_info("[WorkBuddy] stage=desktop_sync result=updated");
    }
    Ok(saved)
}

static ATTEMPTS: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Default::default);

fn begin_attempt(id: &str, now: Instant) -> bool {
    let mut attempts = ATTEMPTS.lock().unwrap_or_else(|e| e.into_inner());
    attempts.retain(|_, at| now.saturating_duration_since(*at).as_millis() < COOLDOWN as u128);
    if attempts.contains_key(id) {
        return false;
    }
    attempts.insert(id.to_owned(), now);
    true
}

pub(super) async fn renew(account: &mut WorkbuddyAccount) -> Result<Option<String>, String> {
    let before = account.clone();
    let (local, owned) = tokio::task::spawn_blocking(move || reconcile(before))
        .await
        .map_err(|e| e.to_string())??;
    if owned || !same_credentials(account, &local) {
        if owned {
            logger::log_info("[WorkBuddy] stage=renewal result=desktop_owned");
        }
        *account = local;
        return Ok(None);
    }
    let Some(refresh) = account
        .refresh_token
        .as_deref()
        .filter(|v| !v.trim().is_empty())
    else {
        return Ok(None);
    };
    let now = chrono::Utc::now().timestamp_millis();
    let recent = last_refresh(account.auth_raw.as_ref())
        .is_some_and(|last| (0..COOLDOWN).contains(&now.saturating_sub(last)));
    if recent || !begin_attempt(&account.id, Instant::now()) {
        return Ok(None);
    }
    let result =
        workbuddy_oauth::refresh_token(&account.access_token, refresh, account.domain.as_deref())
            .await;
    let before = account.clone();
    let mut next = before.clone();
    let result =
        result.and_then(|data| set_tokens(&mut next, &data, chrono::Utc::now().timestamp_millis()));
    if let Err(e) = result {
        // The desktop may have rotated the token during our request.
        let (local, _) = tokio::task::spawn_blocking(move || reconcile(before))
            .await
            .map_err(|e| e.to_string())??;
        if !same_credentials(account, &local) {
            *account = local;
            return Ok(None);
        }
        logger::log_warn(if workbuddy_oauth::refresh_revoked(&e) {
            "[WorkBuddy] stage=renewal result=revoked"
        } else {
            "[WorkBuddy] stage=renewal result=failed"
        });
        return Ok(Some(e));
    }
    logger::log_info("[WorkBuddy] stage=renewal result=accepted");
    *account = tokio::task::spawn_blocking(move || store_tokens(&before, next, true))
        .await
        .map_err(|e| e.to_string())??;
    Ok(None)
}

pub(super) async fn query_with_renewal(
    account: &mut WorkbuddyAccount,
    scheduled: bool,
    renew: impl AsyncFn(&mut WorkbuddyAccount) -> Result<Option<String>, String>,
    query: impl AsyncFn(
        &WorkbuddyAccount,
    ) -> Result<(WorkbuddyOAuthCompletePayload, Option<String>), String>,
) -> Result<(WorkbuddyOAuthCompletePayload, Option<String>), String> {
    let mut failure = if scheduled {
        renew(account).await?
    } else {
        None
    };
    let (mut payload, mut error) = query(account).await?;
    // A 401 can arrive before the advertised expiry. Only replay with a
    // different access token, and never renew twice for the same query.
    if !scheduled
        && error
            .as_deref()
            .is_some_and(workbuddy_oauth::quota_unauthorized)
    {
        let rejected = account.access_token.clone();
        failure = renew(account).await?;
        if account.access_token != rejected {
            (payload, error) = query(account).await?;
        }
    }
    let error = error
        .map(|e| workbuddy_oauth::classify_quota_refresh_error(failure.as_deref(), &e).to_owned());
    Ok((payload, error))
}

type ResultAccount = Result<WorkbuddyAccount, String>;
static FLIGHTS: LazyLock<Mutex<HashMap<String, watch::Receiver<Option<ResultAccount>>>>> =
    LazyLock::new(Default::default);

pub(super) async fn single_flight(
    id: &str,
    task: impl std::future::Future<Output = ResultAccount> + Send + 'static,
) -> ResultAccount {
    let mut rx = {
        let mut flights = FLIGHTS.lock().map_err(|e| e.to_string())?;
        if let Some(existing) = flights.get(id) {
            existing.clone()
        } else {
            let (tx, rx) = watch::channel(None);
            flights.insert(id.to_owned(), rx.clone());
            let key = id.to_owned();
            tokio::spawn(async move {
                let result = tokio::spawn(task)
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
                let mut flights = FLIGHTS.lock().unwrap_or_else(|e| e.into_inner());
                flights.remove(&key);
                tx.send_replace(Some(result));
            });
            rx
        }
    };
    rx.wait_for(Option::is_some)
        .await
        .map_err(|e| e.to_string())?;
    let result = rx.borrow_and_update().clone();
    result.unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::Cell;

    const NOW: i64 = 1_800_000_000_000;
    const DENIED: &str = "BUDDY_RESOURCE_HTTP: get-user-resource 401";

    fn fixture() -> WorkbuddyAccount {
        serde_json::from_value(json!({
            "id":"wb-rotation", "uid":"owner", "email":"owner@example.test", "created_at":1, "last_used":2,
            "access_token":"access-a", "refresh_token":"refresh-a", "expires_at":NOW+2*DAY,
            "auth_raw":{"auth":{"lastRefreshTime":NOW-600_000,"refreshExpiresAt":NOW+7*DAY}},
            "quota_raw":{"cached":500}
        })).unwrap()
    }

    #[test]
    fn desktop_cadence_supports_legacy_seconds_and_separate_expiries() {
        let mut account = fixture();
        assert!(!due(&account, NOW));
        assert!(due(&account, NOW + DAY));
        account.expires_at = Some((NOW + 600_000) / 1000);
        assert!(due(&account, NOW));
        account.auth_raw = Some(json!({"lastRefreshTime":NOW-240_000}));
        assert!(!due(&account, NOW));
        assert!(due(&account, NOW + 120_000));
        account.expires_at = Some(NOW - 1);
        assert!(due(&account, NOW));
        account.refresh_token = None;
        assert!(!due(&account, NOW));
    }

    #[test]
    fn rotation_preserves_cache_and_writes_independent_refresh_lifetime() {
        let mut account = fixture();
        let original = account.clone();
        set_tokens(
            &mut account,
            &json!({"accessToken":"access-b", "refreshToken":"refresh-b",
            "expiresAt":(NOW+DAY)/1000, "refreshExpiresIn":604800}),
            NOW,
        )
        .unwrap();
        let session = build_default_client_auth_session(&account);
        assert_eq!(session["auth"]["accessToken"], "access-b");
        assert_eq!(session["auth"]["refreshToken"], "refresh-b");
        assert_eq!(session["auth"]["expiresAt"], NOW + DAY);
        assert_eq!(session["auth"]["refreshExpiresAt"], NOW + 7 * DAY);
        assert_eq!(session["auth"]["lastRefreshTime"], NOW);
        assert_eq!(account.quota_raw, original.quota_raw);
        assert!(!same_credentials(&original, &account));
        assert!(!due(&account, NOW + 1));
        set_tokens(
            &mut account,
            &json!({"access_token":"access-c","refresh_token":"refresh-c"}),
            NOW + 1,
        )
        .unwrap();
        assert!(account.auth_raw.as_ref().unwrap()["auth"]
            .get("refreshExpiresAt")
            .is_none());
        assert!(set_tokens(&mut account, &json!({"refreshToken":"broken"}), NOW).is_err());
        assert_eq!(account.refresh_token.as_deref(), Some("refresh-c"));
    }

    #[test]
    fn desktop_session_replacement_can_shorten_the_lifetime() {
        let mut old = fixture();
        let now = chrono::Utc::now().timestamp_millis();
        old.expires_at = Some(now + DAY);
        old.auth_raw.as_mut().unwrap()["auth"]["lastRefreshTime"] = json!(now - 120_000);
        let mut local = build_local_import_payload("new".into(), Some(json!({
            "account":{"uid":"owner"},
            "auth":{"accessToken":"new","refreshToken":"rotated","expiresAt":now+600_000,"lastRefreshTime":now}
        })), None);
        assert!(newer_client_session(&old, &local));
        local.expires_at = Some(now - 10);
        assert!(!newer_client_session(&old, &local));
    }

    #[test]
    fn only_newer_local_session_for_same_owner_and_tenant_is_adopted() {
        let account = fixture();
        let mut local = build_local_import_payload(
            "access-b".into(),
            Some(json!({
                "account":{"uid":"owner","email":"owner@example.test"},
                "auth":{"refreshToken":"refresh-b","expiresAt":NOW+3*DAY,"lastRefreshTime":NOW}
            })),
            None,
        );
        assert!(newer_client_session(&account, &local));
        assert!(desktop_owns_session(&account, &local, || true));
        assert!(!desktop_owns_session(&account, &local, || false));
        local.enterprise_id = Some("other".into());
        assert!(!desktop_owns_session(&account, &local, || panic!(
            "wrong tenant"
        )));
        assert!(!newer_client_session(&account, &local));
        local.enterprise_id = None;
        local.uid = Some("other".into());
        assert!(!desktop_owns_session(&account, &local, || panic!(
            "wrong owner"
        )));
        assert!(!newer_client_session(&account, &local));
        local.uid = account.uid.clone();
        local.auth_raw.as_mut().unwrap()["auth"]["lastRefreshTime"] = json!(NOW - DAY);
        assert!(!newer_client_session(&account, &local));
    }

    #[test]
    fn older_desktop_login_does_not_suppress_a_separate_reauthorization() {
        let account = fixture();
        let mut desktop = build_local_import_payload(
            "previous".into(),
            Some(json!({
                "account":{"uid":"owner"},
                "auth":{"refreshToken":"older", "lastRefreshTime":NOW-DAY}
            })),
            None,
        );
        assert!(!desktop_owns_session(&account, &desktop, || true));
        assert!(!newer_client_session(&account, &desktop));
        desktop.refresh_token = account.refresh_token.clone();
        assert!(desktop_owns_session(&account, &desktop, || true));
        desktop.refresh_token = Some("older".into());
        desktop.auth_raw = None;
        assert!(desktop_owns_session(&account, &desktop, || true));
    }

    #[tokio::test]
    async fn quota_only_renews_when_scheduled_or_unauthorized_and_replays_once() {
        for (expired, rejection, renewals, queries) in [
            (false, None, 0, 1),
            (false, Some("BUDDY_RESOURCE_TIMEOUT"), 0, 1),
            (false, Some(DENIED), 1, 2),
            (true, Some(DENIED), 1, 1),
        ] {
            let mut account = fixture();
            if expired {
                account.expires_at = Some(NOW - 1);
            }
            let renew_count = Cell::new(0);
            let query_count = Cell::new(0);
            let (_, error) = query_with_renewal(
                &mut account,
                expired,
                async |account| {
                    renew_count.set(renew_count.get() + 1);
                    account.access_token = "access-b".into();
                    Ok(None)
                },
                async |account| {
                    query_count.set(query_count.get() + 1);
                    let payload =
                        build_local_import_payload(account.access_token.clone(), None, None);
                    Ok((payload, rejection.map(str::to_owned)))
                },
            )
            .await
            .unwrap();
            assert_eq!((renew_count.get(), query_count.get()), (renewals, queries));
            assert_eq!(error.as_deref(), rejection);
        }
    }

    #[tokio::test]
    async fn ordinary_credit_poll_does_not_rotate_even_when_keeper_is_due() {
        let mut account = fixture();
        account.expires_at = Some(NOW + 60_000);
        assert!(due(&account, NOW));
        let queries = Cell::new(0);
        for rejection in [None, Some(DENIED)] {
            let (_, error) = query_with_renewal(
                &mut account,
                false,
                async |_| {
                    assert!(rejection.is_some());
                    // A running desktop has not supplied a replacement yet.
                    Ok(None)
                },
                async |a| {
                    queries.set(queries.get() + 1);
                    Ok((
                        build_local_import_payload(a.access_token.clone(), None, None),
                        rejection.map(str::to_owned),
                    ))
                },
            )
            .await
            .unwrap();
            assert_eq!(error.as_deref(), rejection);
        }
        assert_eq!(queries.get(), 2);
    }

    #[tokio::test]
    async fn revoked_refresh_does_not_replay_or_treat_network_errors_as_expired() {
        for rejection in [DENIED, "BUDDY_RESOURCE_TIMEOUT"] {
            let mut account = fixture();
            account.expires_at = Some(NOW - 1);
            let queries = Cell::new(0);
            let (_, error) = query_with_renewal(
                &mut account,
                true,
                async |_| Ok(Some("invalid_grant: refresh token revoked".to_owned())),
                async |a| {
                    queries.set(queries.get() + 1);
                    Ok((
                        build_local_import_payload(a.access_token.clone(), None, None),
                        Some(rejection.to_owned()),
                    ))
                },
            )
            .await
            .unwrap();
            assert_eq!(queries.get(), 1);
            assert_eq!(
                error.as_deref(),
                Some(if rejection == DENIED {
                    workbuddy_oauth::REAUTH_REQUIRED
                } else {
                    rejection
                })
            );
        }
    }

    #[tokio::test]
    async fn overlapping_requests_share_failure_then_allow_recovery() {
        let (a, b) = tokio::join!(biased;
            single_flight("wb-shared-test",async { Err("offline".into()) }),
            single_flight("wb-shared-test",async { panic!("duplicate refresh") }),
        );
        assert_eq!(a.unwrap_err(), "offline");
        assert_eq!(b.unwrap_err(), "offline");
        assert!(single_flight("wb-shared-test", async { Ok(fixture()) })
            .await
            .is_ok());
        let now = Instant::now();
        assert!(begin_attempt("wb-cooldown", now));
        assert!(!begin_attempt(
            "wb-cooldown",
            now + std::time::Duration::from_secs(29)
        ));
        assert!(begin_attempt("wb-other", now));
        assert!(begin_attempt(
            "wb-cooldown",
            now + std::time::Duration::from_secs(30)
        ));
    }
}
