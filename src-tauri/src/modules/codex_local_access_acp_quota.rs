//! Anonymous per-platform totals for the authenticated /cockpit/quota scope.
//! Keep only display data in each snapshot. Never return source IDs or credentials.
use super::{injection_acp_member, AcpLaunchPlatform, INJECTION_DISPLAY_ACCOUNT_FILE_LIMIT};
use crate::models::codex_local_access::WorkbuddyCliCredits;
use crate::models::workbuddy::WorkbuddyAccount;
use crate::modules::{
    account, automation::workbuddy_credits, codex_native_api::workbuddy_cli,
    secure_account_storage, t3code_provider_bindings as bindings,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant, SystemTime},
};

#[derive(Clone, Default)]
struct Snapshot {
    plan: Option<String>,
    unavailable: bool,
    stale: bool,
    credits: Option<f64>,
    valid_until_ms: Option<i64>,
    windows: Vec<Window>,
}

#[derive(Clone)]
struct Window {
    id: String,
    label: String,
    percent: i32,
    reset: Option<i64>,
    group: Option<(String, String, String, Vec<String>)>,
}

fn reset_seconds(raw: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|t| t.timestamp())
        .filter(|v| *v > 0)
}

fn antigravity(source: &crate::models::Account) -> Snapshot {
    let quota = source.quota.as_ref();
    let mut result = Snapshot {
        plan: bindings::antigravity_plan(quota).map(str::to_owned),
        unavailable: source.disabled
            || source.pending_oauth
            || source.token.refresh_token.trim().is_empty()
            || quota.is_some_and(|q| q.is_forbidden),
        stale: source.quota_error.is_some() || quota.is_some_and(|q| q.quota_data_stale),
        ..Default::default()
    };
    let Some(quota) = quota else { return result };
    result.credits = quota
        .credits
        .iter()
        .filter_map(|c| {
            c.credit_amount
                .as_ref()?
                .replace(',', "")
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
        })
        .reduce(|a, b| a + b);
    if !quota.quota_summary_stale {
        for group in quota.quota_summary_groups.iter().flatten() {
            for w in &group.windows {
                result.windows.push(Window {
                    id: w.id.clone(),
                    label: group.name.clone(),
                    percent: w.percentage,
                    reset: reset_seconds(&w.reset_time),
                    group: Some((
                        group.id.clone(),
                        group.name.clone(),
                        w.period.clone(),
                        group.models.clone(),
                    )),
                });
            }
        }
    }
    // The summary and the legacy models array may describe the very same buckets.
    if result.windows.is_empty() {
        result.windows = quota
            .models
            .iter()
            .map(|m| Window {
                id: m.name.clone(),
                label: m.display_name.clone().unwrap_or_else(|| m.name.clone()),
                percent: m.percentage,
                reset: reset_seconds(&m.reset_time),
                group: None,
            })
            .collect();
    }
    result
}

// Both the chooser and the footer must select observations with the same
// freshness policy. An old CLI balance is only for the labelled local UI.
pub(super) fn can_use_initial_desktop(cli: &WorkbuddyCliCredits) -> bool {
    cli.updated_at.is_none()
        && !cli.login_unavailable
        && matches!(cli.error, None | Some("queue_timeout"))
}

pub(super) fn current_cli_balance(cli: &WorkbuddyCliCredits) -> Option<f64> {
    cli.updated_at?;
    // A local queue timeout never touched billing or invalidated the login.
    if cli.stale || cli.error.is_some_and(|e| e != "queue_timeout") || cli.login_unavailable {
        return None;
    }
    cli.remaining.filter(|n| n.is_finite() && *n >= 0.0)
}

pub(super) fn desktop_deadline(source: &WorkbuddyAccount) -> Option<i64> {
    if source
        .refresh_token
        .as_deref()
        .is_some_and(|s| !s.is_empty())
    {
        return None;
    }
    source
        .expires_at
        .map(crate::modules::workbuddy_account::renewal::millis)
}

pub(super) fn desktop_unavailable(source: &WorkbuddyAccount, now: i64) -> bool {
    source.access_token.trim().is_empty()
        || source
            .enterprise_id
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
        || matches!(
            source.status.as_deref(),
            Some("reauth_required" | "reauthorization_required")
        )
        || source.quota_query_last_error.as_deref()
            == Some(crate::modules::workbuddy_oauth::REAUTH_REQUIRED)
        || desktop_deadline(source).is_some_and(|expiry| expiry <= now)
        || (source.status.as_deref() == Some("expired")
            && !source
                .refresh_token
                .as_deref()
                .is_some_and(|s| !s.is_empty()))
}

fn workbuddy(source: &WorkbuddyAccount, now: i64) -> Snapshot {
    let credits = workbuddy_credits::read(source, now);
    Snapshot {
        plan: bindings::extensions::workbuddy_display_plan(source),
        unavailable: desktop_unavailable(source, now),
        stale: source.quota_query_last_error.is_some(),
        credits: credits.remaining_credits,
        valid_until_ms: credits
            .expirations
            .first()
            .map(|lot| lot.0)
            .into_iter()
            .chain(desktop_deadline(source).filter(|t| *t > now))
            .min(),
        ..Default::default()
    }
}

fn with_cli_credits(desktop: Option<Snapshot>, cli: &WorkbuddyCliCredits) -> Snapshot {
    let mut result = desktop.unwrap_or_default();
    if can_use_initial_desktop(cli)
        && !result.unavailable
        && !result.stale
        && result.credits.is_some()
    {
        return result;
    }
    result.credits = current_cli_balance(cli);
    result.stale = result.credits.is_none();
    // A failed balance refresh does not revoke the independent login, nor
    // does the state of the desktop token decide if this CLI can be used.
    result.unavailable = cli.login_unavailable;
    result
}

struct Cached {
    modified: SystemTime,
    size: u64,
    read_at: Instant,
    snapshot: Snapshot,
}

fn read(root: &Path, platform: AcpLaunchPlatform, id: &str) -> Option<Snapshot> {
    let now = chrono::Utc::now().timestamp_millis();
    let desktop = read_desktop(root, platform, id, now);
    if platform == AcpLaunchPlatform::Workbuddy {
        let member = format!("workbuddy-oauth:{id}");
        if let Some(cli) = workbuddy_cli::credit_status(&member, now) {
            return Some(with_cli_credits(desktop, &cli));
        }
    }
    desktop
}

fn read_desktop(root: &Path, platform: AcpLaunchPlatform, id: &str, now: i64) -> Option<Snapshot> {
    let dir = match platform {
        AcpLaunchPlatform::Workbuddy => "workbuddy_accounts",
        AcpLaunchPlatform::Antigravity => "accounts",
    };
    let path = root.join(dir).join(format!("{id}.json"));
    let metadata = match std::fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Some(Snapshot {
                unavailable: true,
                ..Default::default()
            })
        }
        Err(_) => return None,
    };
    if !metadata.is_file() || metadata.len() > INJECTION_DISPLAY_ACCOUNT_FILE_LIMIT {
        return None;
    }
    let modified = metadata.modified().ok()?;
    let size = metadata.len();
    static CACHE: LazyLock<Mutex<HashMap<PathBuf, Cached>>> = LazyLock::new(Default::default);
    if let Some(cached) = CACHE.lock().ok()?.get(&path) {
        if (modified, size) == (cached.modified, cached.size)
            && cached.read_at.elapsed() < Duration::from_secs(45)
            && cached.snapshot.valid_until_ms.is_none_or(|at| at > now)
        {
            return Some(cached.snapshot.clone());
        }
    }
    let snapshot = match platform {
        AcpLaunchPlatform::Workbuddy => {
            let source: crate::models::workbuddy::WorkbuddyAccount =
                secure_account_storage::read_at(root, &path).ok()?;
            if source.id != id {
                return None;
            }
            workbuddy(&source, now)
        }
        AcpLaunchPlatform::Antigravity => {
            let source: crate::models::Account =
                secure_account_storage::read_at(root, &path).ok()?;
            if source.id != id {
                return None;
            }
            antigravity(&source)
        }
    };
    let mut cache = CACHE.lock().ok()?;
    if cache.len() >= 512 {
        cache.clear();
    }
    cache.insert(
        path,
        Cached {
            modified,
            size,
            read_at: Instant::now(),
            snapshot: snapshot.clone(),
        },
    );
    Some(snapshot)
}

#[derive(Default)]
struct Pool {
    count: usize,
    available: usize,
    cooling: usize,
    abnormal: usize,
    reported: usize,
    credits: f64,
    plans: BTreeMap<String, usize>,
    windows: BTreeMap<String, (Window, i64, usize)>,
}

impl Pool {
    fn add(&mut self, snapshot: Option<Snapshot>, cooling: bool, platform: AcpLaunchPlatform) {
        self.count += 1;
        let Some(snapshot) = snapshot else { return };
        if let Some(plan) = snapshot.plan {
            *self.plans.entry(plan).or_default() += 1;
        }
        if snapshot.unavailable {
            self.abnormal += 1;
            return;
        }
        if cooling {
            self.cooling += 1;
        }
        if snapshot.stale {
            return;
        }
        if !cooling {
            if platform == AcpLaunchPlatform::Workbuddy && snapshot.credits == Some(0.0) {
                self.abnormal += 1;
            } else if snapshot.credits.is_some() || !snapshot.windows.is_empty() {
                self.available += 1;
            }
        }
        if let Some(credits) = snapshot.credits {
            self.reported += 1;
            self.credits += credits;
        }
        let mut seen = HashSet::new();
        for window in snapshot.windows {
            if !(0..=100).contains(&window.percent) || !seen.insert(window.id.clone()) {
                continue;
            }
            let (item, sum, n) = self
                .windows
                .entry(window.id.clone())
                .or_insert_with(|| (window.clone(), 0, 0));
            *sum += i64::from(window.percent);
            *n += 1;
            item.reset = item.reset.into_iter().chain(window.reset).min();
            if item.group.is_none() && window.group.is_some() {
                *item = Window {
                    reset: item.reset,
                    ..window
                };
            }
        }
    }

    fn value(self, platform: AcpLaunchPlatform) -> Value {
        let windows = self
            .windows
            .into_values()
            .map(|(w, total, n)| {
                let reset = w.reset.and_then(|s| chrono::DateTime::from_timestamp(s, 0));
                let mut row = json!({
                    "id": w.id,
                    "label": w.label,
                    "count": n,
                    "remainingPercent": (total as f64 / n as f64).round() as i64,
                    "resetTime": reset.map(|t| t.to_rfc3339()),
                });
                if let Some((group, name, period, models)) = w.group {
                    row["group"] =
                        json!({"id": group, "name": name, "period": period, "models": models});
                }
                row
            })
            .collect::<Vec<_>>();
        json!({
            "driver": platform.slug(),
            "name": platform.name(),
            "count": self.count,
            "available": self.available,
            "abnormal": self.abnormal,
            "cooling": self.cooling,
            "unconfirmed": self.count - self.available - self.abnormal - self.cooling,
            "plans": self.plans,
            "credits": (self.reported > 0).then_some(self.credits),
            "reported": self.reported,
            "windows": windows,
        })
    }
}

// Called by the local footer worker after matching the thread and gateway.
// A historic log entry alone must not expose an account removed from this key.
pub(crate) fn injection_member_quota(
    root: &Path,
    collection: &crate::models::codex_local_access::CodexLocalAccessCollection,
    key_id: &str,
    member: &str,
) -> Option<Value> {
    let (platform, id) = injection_acp_member(member)?;
    if super::service_account_paused(collection, member)
        || !super::injection_choice_members(collection, key_id)?
            .iter()
            .any(|m| m == member)
    {
        return None;
    }
    let snapshot = read(root, platform, id)?;
    let mut single = Pool::default();
    single.add(Some(snapshot), false, platform);
    let mut quota = single.value(platform);
    Some(json!({
        "driver": platform.slug(),
        "credits": quota["credits"].take(),
        "windows": quota["windows"].take(),
    }))
}

pub(super) async fn summaries(
    ids: &[String],
    cooling: &HashSet<String>,
) -> Result<Vec<Value>, super::native_contract::ServiceError> {
    static READ: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let failure = || {
        super::native_error(
            503,
            "service_unavailable",
            "Platform quota snapshot unavailable",
        )
    };
    let mut pools = BTreeMap::new();
    let deadline = tokio::time::Instant::now() + Duration::from_millis(1500);
    let mut seen = HashSet::new();
    for batch in ids.chunks(8) {
        let batch = batch
            .iter()
            .filter(|id| seen.insert(id.as_str()))
            .cloned()
            .collect::<Vec<_>>();
        let values = tokio::time::timeout_at(deadline, async move {
            let permit = READ.acquire().await.map_err(|_| failure())?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let root = account::get_data_dir().ok();
                batch
                    .into_iter()
                    .filter_map(|member| {
                        let (platform, id) = injection_acp_member(&member)?;
                        let value = root.as_deref().and_then(|root| read(root, platform, id));
                        Some((platform, member, value))
                    })
                    .collect::<Vec<_>>()
            })
            .await
            .map_err(|_| failure())
        })
        .await
        .map_err(|_| failure())??;
        for (platform, id, snapshot) in values {
            let (_, pool) = pools
                .entry(platform.slug())
                .or_insert_with(|| (platform, Pool::default()));
            pool.add(snapshot, cooling.contains(&id), platform);
        }
        tokio::task::yield_now().await;
    }
    Ok(pools
        .into_values()
        .map(|(platform, pool)| pool.value(platform))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workbuddy_cli_quota_is_current_even_with_expired_desktop_and_never_counted_twice() {
        let now = chrono::Utc::now().timestamp_millis();
        let desktop = Snapshot {
            plan: Some("FREE".into()),
            unavailable: true,
            stale: true,
            credits: Some(200.0),
            ..Default::default()
        };
        let mut cli = WorkbuddyCliCredits {
            updated_at: Some(now),
            remaining: Some(19.95),
            stale: false,
            ..Default::default()
        };
        cli.error = Some("queue_timeout");
        assert_eq!(current_cli_balance(&cli), Some(19.95));
        cli.stale = true;
        assert_eq!(current_cli_balance(&cli), None);
        cli.error = None;
        cli.stale = false;
        let driver = AcpLaunchPlatform::Workbuddy;
        let mut pool = Pool::default();
        pool.add(
            Some(with_cli_credits(Some(desktop.clone()), &cli)),
            false,
            driver,
        );
        cli.stale = true;
        pool.add(Some(with_cli_credits(Some(desktop), &cli)), false, driver);
        let result = pool.value(driver);
        assert_eq!(result["count"], 2);
        assert_eq!(result["available"], 1);
        assert_eq!(result["reported"], 1);
        assert_eq!(result["unconfirmed"], 1);
        assert_eq!(result["abnormal"], 0);
        assert_eq!(result["credits"], 19.95);
        let healthy = Snapshot {
            credits: Some(11.5),
            ..Default::default()
        };
        let fallback = with_cli_credits(Some(healthy), &WorkbuddyCliCredits::default());
        assert_eq!(fallback.credits, Some(11.5));
        let failed = WorkbuddyCliCredits {
            error: Some("quota_unavailable"),
            ..Default::default()
        };
        assert!(with_cli_credits(Some(fallback.clone()), &failed)
            .credits
            .is_none());
        cli.login_unavailable = true;
        let blocked = with_cli_credits(Some(fallback), &cli);
        assert!(blocked.unavailable && blocked.credits.is_none());
    }

    #[test]
    fn workbuddy_desktop_cache_advances_at_each_credit_deadline_without_a_file_change() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("workbuddy_accounts");
        std::fs::create_dir(&dir).unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        let gift = "TCACA_code_029_6wCGEWquYy";
        let data = json!({
            "id":"cache", "email":"fixture@example.invalid", "access_token":"fixture",
            "created_at":1, "last_used":1,
            "quota_raw":{"userResource":{"data":{"resources":[
                {"PackageCode":gift, "Status":0, "remaining":1.25, "ExpiredTime":now+1000},
                {"PackageCode":gift, "Status":0, "remaining":40, "ExpiredTime":now+2000}
            ]}}}
        });
        std::fs::write(dir.join("cache.json"), data.to_string()).unwrap();
        let snapshot =
            |at| read_desktop(root.path(), AcpLaunchPlatform::Workbuddy, "cache", at).unwrap();
        assert_eq!(snapshot(now).credits, Some(41.25));
        assert_eq!(snapshot(now + 1000).credits, Some(40.0));
        assert_eq!(snapshot(now + 1000).valid_until_ms, Some(now + 2000));
        assert_eq!(snapshot(now + 2000).credits, None);
    }

    #[test]
    fn unknown_and_cooling_do_not_become_missing_accounts_or_extra_credits() {
        let mut pool = Pool::default();
        let driver = AcpLaunchPlatform::Workbuddy;
        let account = Snapshot {
            plan: Some("FREE".into()),
            credits: Some(7.5),
            ..Default::default()
        };
        pool.add(Some(account.clone()), false, driver);
        pool.add(Some(account.clone()), true, driver);
        pool.add(
            Some(Snapshot {
                stale: true,
                ..account.clone()
            }),
            false,
            driver,
        );
        pool.add(
            Some(Snapshot {
                unavailable: true,
                ..account
            }),
            false,
            driver,
        );
        pool.add(None, false, driver);
        let result = pool.value(driver);
        assert_eq!(result["count"], 5);
        assert_eq!(result["reported"], 2);
        assert_eq!(result["credits"], 15.0);
        assert_eq!(result["unconfirmed"], 2);
        assert_eq!(result["available"], 1);
        assert_eq!(result["cooling"], 1);
        assert_eq!(result["abnormal"], 1);
    }

    #[test]
    fn antigravity_groups_average_only_reporting_accounts_and_keep_the_first_reset() {
        let mut pool = Pool::default();
        let driver = AcpLaunchPlatform::Antigravity;
        for (percent, reset) in [(90, "2027-02-03T05:00:00Z"), (0, "2027-02-02T05:00:00Z")] {
            let mut source = crate::models::Account::new(
                "private-id".into(),
                "secret@local.test".into(),
                crate::models::TokenData::new(
                    "access".into(),
                    "refresh".into(),
                    3600,
                    None,
                    None,
                    None,
                ),
            );
            source.quota = Some(serde_json::from_value(json!({
                "models":[{"name":"gemini-5h","percentage":88,"reset_time":reset}],
                "last_updated":1,"tier_id":"g1-pro-tier",
                "quota_summary_groups":[{"id":"gemini","name":"Gemini","models":["gemini-4-neon"],
                   "windows":[{"id":"gemini-5h","period":"5h","percentage":percent,"reset_time":reset}]}]
            })).unwrap());
            pool.add(Some(antigravity(&source)), false, driver);
        }
        pool.add(Some(Snapshot::default()), false, driver);
        let result = pool.value(driver);
        assert_eq!(result["plans"]["g1-pro-tier"], 2);
        assert_eq!(result["unconfirmed"], 1);
        assert_eq!(result["windows"].as_array().unwrap().len(), 1);
        let window = &result["windows"][0];
        assert_eq!(window["count"], 2);
        assert_eq!(window["remainingPercent"], 45);
        assert_eq!(window["resetTime"], "2027-02-02T05:00:00+00:00");
        assert!(!result.to_string().contains("secret@"));
        assert!(!result.to_string().contains("private-id"));
    }

    #[test]
    fn a_changed_snapshot_is_reread_and_a_deleted_source_is_not_cached_as_healthy() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("workbuddy_accounts");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("test.json");
        let snapshot = || read(temp.path(), AcpLaunchPlatform::Workbuddy, "test");
        let write = |id: &str, remaining: &str| {
            std::fs::write(&file,json!({
            "id":id,"email":"a@b.test","access_token":"access","created_at":1,"last_used":1,
            "quota_raw":{"userResource":{"data":{"resourceSummary":{"Packages":[{"CycleRemainCapacity":remaining}]}}}}
        }).to_string()).unwrap()
        };
        write("test", "10.45");
        assert_eq!(snapshot().unwrap().credits, Some(10.45));
        let member = "workbuddy-oauth:test";
        let mut service: crate::models::codex_local_access::CodexLocalAccessCollection =
            serde_json::from_value(json!({
                "gatewayMode":"native","enabled":true,"port":1455,"apiKey":"fixture",
                "accountIds":[member],"createdAt":1,"updatedAt":1
            }))
            .unwrap();
        let primary = super::super::NATIVE_PRIMARY_CALLER;
        let quota = injection_member_quota(temp.path(), &service, primary, member).unwrap();
        assert_eq!(
            quota,
            json!({"driver":"workbuddy","credits":10.45,"windows":[]})
        );
        assert!(injection_member_quota(temp.path(), &service, "other", member).is_none());
        service.paused_account_ids.push(member.to_owned());
        assert!(injection_member_quota(temp.path(), &service, primary, member).is_none());
        service.paused_account_ids.clear();
        write("test", "0");
        assert_eq!(snapshot().unwrap().credits, Some(0.0));
        assert_eq!(
            injection_member_quota(temp.path(), &service, primary, member).unwrap()["credits"],
            0.0
        );
        service.account_ids.clear();
        assert!(injection_member_quota(temp.path(), &service, primary, member).is_none());
        write("other", "9");
        assert!(snapshot().is_none());
        std::fs::remove_file(&file).unwrap();
        assert!(snapshot().unwrap().unavailable);
    }
}
