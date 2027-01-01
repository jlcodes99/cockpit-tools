//! Single-use loopback probe. Offline peers and the explicitly opted-in
//! two-account check exercise the same selector, admission and continuation.
use super::*;
use crate::modules::codex_native_api::workbuddy_cli::{self, Binding};

fn fake(root: &std::path::Path, slot: &str) -> Arc<Binding> {
    let mut cli = Binding::fixture_with_subject(&format!("workbuddy-oauth:{slot}"), slot);
    let b = Arc::get_mut(&mut cli).unwrap();
    b.home = root.join(slot);
    b.entry = b.home.join("offline.cjs");
    b.node = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("node.exe"))
        .find(|p| p.is_file())
        .unwrap();
    std::fs::create_dir_all(b.home.join(".codebuddy")).unwrap();
    std::fs::write(b.home.join("fixture-user"), slot).unwrap();
    std::fs::write(&b.entry, include_str!("workbuddy_cli_fixture.cjs")).unwrap();
    cli
}

async fn pair(
    url: &str,
    key: &str,
    profiles: &[Arc<Binding>],
    mut rx: mpsc::Receiver<Check<Receipt>>,
) -> Check<()> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|_| "test client failed")?;
    let a = format!("A-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let b = format!("B-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let ta = Uuid::new_v4().to_string();
    let tb = Uuid::new_v4().to_string();
    for p in profiles {
        p.activity.permit_one_prompt(true);
    }
    let (first, second) = tokio::try_join!(
        ask(&client, url, key, DEEPSEEK, &a, None, Some(&ta)),
        ask(&client, url, key, DEEPSEEK, &b, None, Some(&tb)),
    )?;
    let mut left = receipt(&mut rx).await?;
    let mut right = receipt(&mut rx).await?;
    if left.thread.as_deref() == Some(&tb) {
        std::mem::swap(&mut left, &mut right);
    }
    let overlap = left.end_ms.min(right.end_ms) - left.start_ms.max(right.start_ms);
    let spent = left.credits + right.credits;
    if first == second
        || left.model != DEEPSEEK
        || right.model != DEEPSEEK
        || left.thread.as_ref() != Some(&ta)
        || right.thread.as_ref() != Some(&tb)
        || left.member == right.member
        || !profiles
            .iter()
            .all(|p| p.member_id == left.member || p.member_id == right.member)
        || overlap <= 0
    {
        return Err("two independent, overlapping account receipts were not demonstrated");
    }
    eprintln!("CLI_PAIR accounts=2 model=deepseek overlap_ms={overlap} credits={spent}");
    if !spent.is_finite() || spent >= CREDIT_LIMIT {
        return Err("credit guard stopped continuation");
    }
    // No thread header: the previous response alone must resolve the original
    // account. The second CLI has a different marker, even on the same model.
    let owner = profiles
        .iter()
        .find(|p| p.member_id == left.member)
        .ok_or("unknown owner")?;
    owner.activity.permit_one_prompt(true);
    let last = ask(&client, url, key, DEEPSEEK, &a, Some(&first), None).await?;
    let continued = receipt(&mut rx).await?;
    if continued.member != left.member
        || continued.model != DEEPSEEK
        || last == first
        || last == second
    {
        return Err("the continuation changed accounts or repeated a response");
    }
    eprintln!(
        "CLI_PAIR continued_on_original=true credits={}",
        spent + continued.credits
    );
    Ok(())
}

async fn startup_only(
    url: &str,
    key: &str,
    profiles: &[Arc<Binding>],
    mut rx: mpsc::Receiver<Check<Receipt>>,
) -> Check<()> {
    // This filter is inside the stdin writer, not just on the HTTP client.
    // No session/prompt is written, including fallback or empty-answer prompts.
    for profile in profiles {
        profile.activity.permit_one_prompt(false);
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(100))
        .build()
        .map_err(|_| "probe client failed")?;
    let (a, b) = tokio::join!(
        ask(&client, url, key, DEEPSEEK, "A-00000000", None, None),
        ask(&client, url, key, DEEPSEEK, "B-00000000", None, None),
    );
    if a.is_ok() || b.is_ok() || rx.try_recv().is_ok_and(|r| r.is_ok()) {
        return Err("unexpected completion in startup probe");
    }
    for (i, profile) in profiles.iter().enumerate() {
        let blocked = profile
            .activity
            .blocked_prompts
            .load(std::sync::atomic::Ordering::Relaxed);
        eprintln!("CLI_PREFLIGHT slot={} blocked={blocked}", i + 1);
        if blocked != 1 {
            return Err("CLI did not reach the prompt barrier");
        }
    }
    Ok(())
}

async fn gateway(profiles: &[Arc<Binding>], offline: bool, dry: bool) -> Check<()> {
    if profiles.len() != 2
        || profiles[0].member_id == profiles[1].member_id
        || profiles[0].generation == profiles[1].generation
        || profiles[0].home == profiles[1].home
    {
        return Err("distinct logins required");
    }
    let dir = tempfile::tempdir().map_err(|_| "probe directory unavailable")?;
    let key = Uuid::new_v4().to_string();
    let (tx, rx) = mpsc::channel(3);
    let host = Arc::new(Probe {
        delayed_grant: None,
        multi: Some(StandaloneTestPool::new(profiles, offline)),
        fixture: None,
        key: key.clone(),
        receipts: tx,
    });
    let mut server = server::start_with_acp(
        ([127, 0, 0, 1], 0).into(),
        host.clone(),
        dir.path().join("identity.sqlite"),
        Default::default(),
        Some(&host.multi.as_ref().unwrap().pool),
    )
    .await
    .map_err(|_| "probe gateway start failed")?;
    let url = format!("http://{}/v1/responses", server.addr);
    for (i, profile) in profiles.iter().enumerate() {
        profile
            .activity
            .probe_slot
            .store(i + 1, std::sync::atomic::Ordering::Relaxed);
    }
    let result = if dry {
        startup_only(&url, &key, profiles, rx).await
    } else {
        pair(&url, &key, profiles, rx).await
    };
    server
        .shutdown(Duration::from_secs(15))
        .await
        .map_err(|_| "probe gateway shutdown failed")?;
    result
}

#[tokio::test]
async fn standalone_pool_same_model_two_profiles_and_previous_id() {
    let dir = tempfile::tempdir().unwrap();
    let profiles = [fake(dir.path(), "first"), fake(dir.path(), "second")];
    let result = tokio::time::timeout(Duration::from_secs(40), gateway(&profiles, true, false))
        .await
        .unwrap();
    assert_eq!(result, Ok(()));
    let mut counts = profiles
        .iter()
        .map(|p| {
            assert_eq!(p.activity.running(), 0);
            std::fs::read_to_string(p.home.join("prompts"))
                .unwrap()
                .lines()
                .count()
        })
        .collect::<Vec<_>>();
    counts.sort();
    assert_eq!(counts, [1, 2]);
}

#[tokio::test]
async fn standalone_pool_wrong_login_is_local_and_explicit_recheck_recovers() {
    let dir = tempfile::tempdir().unwrap();
    let a = fake(dir.path(), "first");
    let b = fake(dir.path(), "second");
    std::fs::write(a.home.join("fixture-user"), "second").unwrap();
    let probe = |p| {
        tokio::time::timeout(
            Duration::from_secs(15),
            super::super::standalone_workbuddy_catalog(p, None),
        )
    };
    assert!(probe(a.clone()).await.unwrap().is_err());
    assert_eq!(
        a.activity.check().unwrap_err().code,
        "workbuddy_cli_identity_mismatch"
    );
    assert!(b.activity.check().is_ok());
    assert!(probe(b.clone()).await.unwrap().is_ok());
    std::fs::write(a.home.join("fixture-user"), "first").unwrap();
    assert!(probe(a.clone()).await.unwrap().is_ok());
    assert!(a.activity.check().is_ok());
    for p in [a, b] {
        assert!(!p.home.join("prompts").exists());
    }
}

// The first request is granted A, but the second finishes on B before that
// stale grant reaches the thread lock. This is not a lock-contention test.
#[derive(Default)]
pub(super) struct DelayedGrant {
    claimed: std::sync::atomic::AtomicBool,
    selected: tokio::sync::Notify,
    release: tokio::sync::Notify,
}

impl DelayedGrant {
    pub(super) async fn pause_first(&self) -> Result<(), ServiceError> {
        if !self.claimed.swap(true, std::sync::atomic::Ordering::SeqCst) {
            self.selected.notify_one();
            tokio::time::timeout(Duration::from_secs(15), self.release.notified())
                .await
                .map_err(|_| refused())?;
        }
        Ok(())
    }
}

#[tokio::test]
async fn standalone_late_grant_follows_winner_and_never_moves_an_expired_thread() {
    let dir = tempfile::tempdir().unwrap();
    let profiles = [fake(dir.path(), "early-grant"), fake(dir.path(), "winner")];
    let barrier = Arc::new(DelayedGrant::default());
    let key = Uuid::new_v4().to_string();
    let (tx, mut rx) = mpsc::channel(6);
    let host = Arc::new(Probe {
        multi: Some(StandaloneTestPool::new(&profiles, true)),
        delayed_grant: Some(barrier.clone()),
        fixture: None,
        key: key.clone(),
        receipts: tx,
    });
    let mut server = server::start_with_acp(
        ([127, 0, 0, 1], 0).into(),
        host.clone(),
        dir.path().join("identity.sqlite"),
        Default::default(),
        Some(&host.multi.as_ref().unwrap().pool),
    )
    .await
    .unwrap();
    let url = format!("http://{}/v1/responses", server.addr);
    let client = reqwest::Client::builder()
        .no_proxy()
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap();
    let thread = Uuid::new_v4().to_string();
    let marker = "A-c0decafe";
    let slow = client.post(&url).bearer_auth(&key).header("thread-id", &thread)
        .json(&json!({"model": DEEPSEEK, "input":"repeat the marker", "reasoning":{"effort":"low"},
            "tools":[{"type":"function","name":"inert_probe","description":"Test declaration only. Do not call.",
                "parameters":{"type":"object","properties":{},"additionalProperties":false}}]})).send();
    let fast = async {
        tokio::time::timeout(Duration::from_secs(5), barrier.selected.notified())
            .await
            .unwrap();
        let winner = ask(&client, &url, &key, DEEPSEEK, marker, None, Some(&thread))
            .await
            .unwrap();
        barrier.release.notify_one();
        winner
    };
    let (slow, _) = tokio::join!(slow, fast);
    let doc: Value = slow.unwrap().json().await.unwrap();
    assert_eq!(
        doc["status"],
        "completed",
        "stale selection: {:?}",
        doc.pointer("/error/code")
    );
    assert!(doc["output"].to_string().contains(marker));
    for _ in 0..2 {
        assert_eq!(
            receipt(&mut rx).await.unwrap().member,
            profiles[1].member_id
        );
    }
    std::fs::write(profiles[1].home.join("account-changed"), "").unwrap();
    let previous = doc["id"].as_str().unwrap();
    let refused = ask(&client, &url, &key, DEEPSEEK, marker, Some(previous), None).await;
    assert!(refused.is_err());
    assert_eq!(
        profiles[1].activity.check().unwrap_err().code,
        "workbuddy_cli_identity_mismatch"
    );
    assert!(!profiles[0].home.join("prompts").exists());
    assert_eq!(
        std::fs::read_to_string(profiles[1].home.join("prompts"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    ask(&client, &url, &key, DEEPSEEK, "B-cafebabe", None, None)
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(profiles[0].home.join("prompts"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    server.shutdown(Duration::from_secs(10)).await.unwrap();
}

fn approved() -> Check<Vec<Arc<Binding>>> {
    if std::env::var("COCKPIT_WB_CLI_LIVE").as_deref() != Ok("1") {
        return Err("no explicit authorization");
    }
    workbuddy_cli::test_profiles().map_err(|e| e.code)
}

#[tokio::test]
#[ignore = "explicit private profile authorization required; no model prompts"]
async fn standalone_pool_verify_catalogs() -> Check<()> {
    let profiles = approved()?;
    for (i, p) in profiles.into_iter().enumerate() {
        p.activity.permit_one_prompt(false);
        let result = tokio::time::timeout(
            Duration::from_secs(60),
            super::super::standalone_workbuddy_catalog(p.clone(), None),
        )
        .await
        .map_err(|_| "catalog timeout")?;
        let catalog = result.map_err(|_| {
            p.activity
                .check()
                .err()
                .map_or("catalog unavailable", |e| e.code)
        })?;
        let models = catalog
            .pointer("/models/availableModels")
            .and_then(Value::as_array)
            .ok_or("empty catalog")?;
        let flash = models
            .iter()
            .find(|row| row["modelId"] == "deepseek-v4.1-flash")
            .ok_or("missing DeepSeek")?;
        let low = flash
            .pointer("/_meta/effortOptions")
            .and_then(Value::as_array)
            .is_some_and(|levels| levels.iter().any(|l| *l == "low" || l["value"] == "low"));
        if !low {
            return Err("low effort not advertised");
        }
        eprintln!(
            "CLI_PROFILE slot={} identity=verified models={} deepseek_low=true",
            i + 1,
            models.len()
        );
    }
    Ok(())
}

#[tokio::test]
async fn standalone_pool_no_prompt_barrier_blocks_both_writers() {
    let dir = tempfile::tempdir().unwrap();
    let profiles = [fake(dir.path(), "first"), fake(dir.path(), "second")];
    let result = tokio::time::timeout(Duration::from_secs(40), gateway(&profiles, true, true))
        .await
        .unwrap();
    assert_eq!(result, Ok(()));
    for p in profiles {
        assert!(!p.home.join("prompts").exists());
    }
}

#[tokio::test]
#[ignore = "verify independent startup only, blocking all ACP prompts"]
async fn standalone_pool_live_startup_only() -> Check<()> {
    let profiles = approved()?;
    let pair = profiles.get(..2).ok_or("two configured logins required")?;
    gateway(pair, false, true).await
}

#[tokio::test]
#[ignore = "three billable DeepSeek messages; separate opt-in required"]
async fn standalone_pool_live_pair() -> Check<()> {
    if std::env::var("COCKPIT_WB_MULTI_LIVE").as_deref() != Ok("two-profiles-three-prompts") {
        return Err("explicit approval for three messages required");
    }
    let profiles = approved()?;
    let pair = profiles.get(..2).ok_or("two configured logins required")?;
    gateway(pair, false, false).await
}
