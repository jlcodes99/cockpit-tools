use super::*;

fn account(id: &str, plan: &str, quota: Value) -> CodexAccount {
    let mut account = CodexAccount::new(
        id.into(),
        format!("{id}@example.invalid"),
        crate::models::codex::CodexTokens {
            access_token: "fixture".into(),
            refresh_token: None,
            id_token: "fixture".into(),
        },
    );
    account.plan_type = Some(plan.into());
    account.usage_updated_at = Some(1900);
    account.quota = Some(serde_json::from_value(quota).unwrap());
    account
}

fn summary(accounts: &[CodexAccount]) -> Value {
    let scope = accounts
        .iter()
        .map(|account| account.id.clone())
        .collect::<Vec<_>>();
    native_quota_summary(&scope, accounts, &HashSet::new(), 2000, &HashMap::new())
}

#[test]
fn multi_week_free_quota_does_not_inflate_team_weekly_sum_or_capacity() {
    let accounts = [
        account(
            "team-a",
            "team",
            json!({
                "hourly_percentage":70, "hourly_window_minutes":300,
                "weekly_percentage":95, "weekly_window_minutes":10080
            }),
        ),
        account(
            "team-b",
            "team",
            json!({
                "hourly_percentage":62, "hourly_window_minutes":300,
                "weekly_percentage":94, "weekly_window_minutes":10080
            }),
        ),
        account(
            "free",
            "free",
            json!({
                "hourly_percentage":29, "hourly_window_minutes":43200,
                "hourly_window_present":true,
                "weekly_percentage":100, "weekly_window_present":false
            }),
        ),
    ];
    let result = summary(&accounts);
    assert_eq!(result["weeklyRemainingPercent"], 189);
    assert_eq!(result["weeklyCapacityPercent"], 200);
    assert_eq!(result["fiveHourRemainingPercent"], 132);
    assert_eq!(result["fiveHourCapacityPercent"], 200);
    assert_eq!(result["accountCount"], 3);
    assert_eq!(result["includedAccountCount"], 3);
    assert_eq!(result["remainingPercent"], 161);
    assert_eq!(result["resumeReady"], true);
    let plans = result["plans"].as_array().unwrap();
    let free = plans.iter().find(|plan| plan["plan"] == "free").unwrap();
    assert_eq!(free["count"], 1);
    assert!(free["weeklyRemainingPercent"].is_null());
    let team = plans.iter().find(|plan| plan["plan"] == "team").unwrap();
    assert_eq!(team["weeklyRemainingPercent"], 189);

    // The multi-week quota still has its own menu-bar bucket; it is not lost
    // or reclassified as a standard week just to make the footer totals match.
    let mut menu_windows = Vec::new();
    for account in &accounts {
        let quota = account.quota.as_ref().unwrap();
        add_api_service_window_sum(
            &mut menu_windows,
            quota.hourly_window_minutes,
            "5h",
            quota.hourly_percentage,
        );
        if quota.weekly_window_present != Some(false) {
            add_api_service_window_sum(
                &mut menu_windows,
                quota.weekly_window_minutes,
                "weekly",
                quota.weekly_percentage,
            );
        }
    }
    assert_eq!(
        menu_windows
            .iter()
            .find(|window| window.key == "weekly")
            .unwrap()
            .percentage,
        189
    );
    assert_eq!(
        menu_windows
            .iter()
            .find(|window| window.key == "5week")
            .unwrap()
            .percentage,
        29
    );
}

#[test]
fn fixed_footer_windows_match_menu_buckets_for_either_quota_slot() {
    for minutes in [
        1, 60, 240, 241, 300, 301, 360, 1440, 7200, 10078, 10079, 10080, 10081, 20160, 43200,
    ] {
        let (bucket, _, _) = api_service_window_bucket(Some(minutes), "5h");
        for primary in [true, false] {
            let result = summary(&[account(
                "fixture",
                "free",
                json!({
                    "hourly_percentage":37, "hourly_window_minutes":minutes,
                    "hourly_window_present":primary,
                    "weekly_percentage":37, "weekly_window_minutes":minutes,
                    "weekly_window_present":!primary
                }),
            )]);
            for (key, remaining, capacity) in [
                ("weekly", "weeklyRemainingPercent", "weeklyCapacityPercent"),
                ("5h", "fiveHourRemainingPercent", "fiveHourCapacityPercent"),
            ] {
                let expected = (bucket == key).then_some(37);
                assert_eq!(
                    result[remaining],
                    json!(expected),
                    "minutes={minutes}, primary={primary}, {key}"
                );
                assert_eq!(
                    result[capacity],
                    json!(expected.map(|_| 100)),
                    "minutes={minutes}, primary={primary}, {key}"
                );
            }
            assert_eq!(result["includedAccountCount"], 1);
            assert_eq!(result["remainingPercent"], 37);
            assert_eq!(result["resumeReady"], true);
        }
    }
}

#[test]
fn default_durations_follow_menu_buckets_and_weekly_exhaustion_is_preserved() {
    for minutes in [Value::Null, json!(0), json!(-1)] {
        let result = summary(&[account(
            "fixture",
            "team",
            json!({
                "hourly_percentage":80, "hourly_window_minutes":minutes,
                "weekly_percentage":60, "weekly_window_minutes":minutes
            }),
        )]);
        assert_eq!(result["fiveHourRemainingPercent"], 80);
        assert_eq!(result["weeklyRemainingPercent"], 60);
        assert_eq!(result["fiveHourCapacityPercent"], 100);
        assert_eq!(result["weeklyCapacityPercent"], 100);
    }
    let result = summary(&[account(
        "fixture",
        "team",
        json!({
            "hourly_percentage":80, "weekly_percentage":0
        }),
    )]);
    assert_eq!(result["fiveHourRemainingPercent"], 0);
    assert_eq!(result["weeklyRemainingPercent"], 0);
    assert_eq!(result["resumeReady"], false);

    let result = summary(&[account(
        "fixture",
        "team",
        json!({
            "hourly_percentage":0, "weekly_percentage":60
        }),
    )]);
    assert_eq!(result["fiveHourRemainingPercent"], 0);
    assert_eq!(result["weeklyRemainingPercent"], 60);
    assert_eq!(result["resumeReady"], false);
}
