//! Universal Antigravity Quota Capacity Calibration engine (strictly read-only).
//!
//! Correlates monotonic quota percentage drops from `platform-quota-history-v1.sqlite`
//! with exact token spend from `antigravity_token_usage` using time-aware official pricing
//! to estimate:
//! - Equivalent API USD value of 100% of a weekly pool and 5-hour pool
//! - Effective 5-hour vs weekly pool ratio
//! - Equivalent token capacity & remaining tokens for Hydrogen, Helium, Neon, and Carbon under the
//!   user's observed prompt-cache hit structure
//! - Automatic reset-cycle segmentation (`reset_at` boundary clustering) with sample confidence

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use chrono::Utc;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::modules::{account, account_usage_attribution, platform_quota_history};

use super::models::format_model_display_name;
use super::pricing::{estimate_exact_cost_usd_at, resolve_model_pricing_at};
use super::types::{ResolvedTurnGroup, ScanResult};
use super::{read_snapshot_if_matching, resolve_storage_dir, run_coordinated_scan};

const PLATFORM: &str = "antigravity";
const RESET_TIME_JUMP_THRESHOLD_MS: i64 = 12 * 3_600 * 1_000;
const RESET_REM_JUMP_THRESHOLD_PCT: i32 = 20;
const RESET_CLUSTER_WINDOW_MS: i64 = 90 * 60 * 1_000;
const ERA_PRE_BUFFER_MS: i64 = 5 * 60 * 1_000;
const WEEKLY_BUCKET_SEC: i64 = 3_600;
const H5_BUCKET_SEC: i64 = 600;
const MIN_OBSERVED_MIX_TOKENS: u64 = 500_000;
const MAX_CALIBRATION_LOOKBACK_MS: i64 = 180 * 86_400 * 1_000;
const MAX_OBSERVATIONS_PER_ACCOUNT: i64 = 25_000;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaCalibrationRequest {
    pub tier: Option<String>,
    pub account_id: Option<String>,
    pub since_ms: Option<i64>,
    pub until_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaCalibrationAccountSummary {
    pub account_id: String,
    pub email: String,
    pub tier: String,
    pub subscription_tier: Option<String>,
    pub in_scope: bool,
    pub weekly_remaining: Option<i32>,
    pub weekly_reset_at: Option<i64>,
    pub h5_remaining: Option<i32>,
    pub h5_reset_at: Option<i64>,
    pub third_party_remaining: Option<i32>,
    pub third_party_reset_at: Option<i64>,
    pub latest_observed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaResetEvent {
    pub event_start_ms: i64,
    pub event_end_ms: i64,
    pub account_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaModelCapacity {
    pub model_id: String,
    pub display_name: String,
    pub blended_usd_per_million: f64,
    pub weekly_tokens: Option<f64>,
    pub h5_tokens: Option<f64>,
    pub estimated_remaining_weekly_tokens: Option<f64>,
    pub estimated_remaining_h5_tokens: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaCalibrationModelBreakdown {
    pub model_id: String,
    pub display_name: String,
    pub turns: u64,
    pub total_tokens: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaCalibrationAccountDrop {
    pub account_id: String,
    pub email: String,
    pub tier: String,
    pub subscription_tier: Option<String>,
    pub weekly_drop: i64,
    pub h5_drop: i64,
    pub third_party_drop: i64,
    pub start_weekly: Option<i32>,
    pub end_weekly: Option<i32>,
    pub start_5h: Option<i32>,
    pub end_5h: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaCalibrationEra {
    pub id: String,
    pub index: usize,
    pub is_current: bool,
    pub start_ms: i64,
    pub end_ms: i64,
    pub weekly_drop: i64,
    pub h5_drop: i64,
    pub third_party_drop: i64,
    pub ratio_5h_to_weekly: Option<f64>,
    pub gemini_turns: u64,
    pub third_party_turns: u64,
    pub total_tokens: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub cache_hit_pct: f64,
    pub gemini_cost_usd: f64,
    pub third_party_cost_usd: f64,
    pub est_weekly_usd: Option<f64>,
    pub est_5h_usd: Option<f64>,
    pub proj_weekly_from_5h_usd: Option<f64>,
    pub best_weekly_usd: Option<f64>,
    pub best_5h_usd: Option<f64>,
    pub mix_is_observed: bool,
    pub confidence: String,
    pub model_capacities: Vec<QuotaModelCapacity>,
    pub by_model: Vec<QuotaCalibrationModelBreakdown>,
    pub per_account: Vec<QuotaCalibrationAccountDrop>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartTierEstimate {
    pub tier: String,
    pub account_count: usize,
    pub weekly_usd: Option<f64>,
    pub h5_usd: Option<f64>,
    pub ratio_5h_to_weekly: Option<f64>,
    pub neon_weekly_tokens: Option<f64>,
    pub neon_h5_tokens: Option<f64>,
    pub neon_remaining_weekly_tokens: Option<f64>,
    pub neon_blended_usd_per_million: f64,
    pub model_capacities: Vec<QuotaModelCapacity>,
    pub cache_hit_pct: Option<f64>,
    pub mix_is_observed: bool,
    pub sample_spend_usd: f64,
    pub sample_weekly_drop: i64,
    pub sample_h5_drop: i64,
    pub sample_window_days: u32,
    pub sample_window_start_ms: i64,
    pub sample_window_end_ms: i64,
    pub confidence: String,
    pub is_shared_pool_detected: bool,
    pub remote_drop_ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartAccountUsageBreakdown {
    pub account_id: String,
    pub email: String,
    pub tier: String,
    pub subscription_tier: Option<String>,
    pub weekly_remaining: Option<i32>,
    pub weekly_reset_at: Option<i64>,
    pub h5_remaining: Option<i32>,
    pub h5_reset_at: Option<i64>,
    pub is_shared_carpool: bool,
    pub remote_drop_ratio: f64,
    pub current_weekly_total_used_pct: Option<i32>,
    pub current_weekly_local_used_pct: Option<f64>,
    pub current_weekly_local_spend_usd: f64,
    pub current_weekly_local_tokens: u64,
    pub current_h5_total_used_pct: Option<i32>,
    pub current_h5_local_used_pct: Option<f64>,
    pub current_h5_local_spend_usd: f64,
    pub current_h5_local_tokens: u64,
    pub last_7d_local_spend_usd: f64,
    pub last_7d_local_tokens: u64,
    pub last_7d_turns: u64,
    pub window_local_spend_usd: f64,
    pub window_local_tokens: u64,
    pub window_turns: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaCalibrationResponse {
    pub generated_at_ms: i64,
    pub has_quota_history: bool,
    pub resolved_tier: String,
    pub selected_account_id: Option<String>,
    pub attribution_mode: String,
    pub available_tiers: Vec<String>,
    pub accounts: Vec<QuotaCalibrationAccountSummary>,
    pub reset_events: Vec<QuotaResetEvent>,
    pub eras: Vec<QuotaCalibrationEra>,
    pub custom_window: Option<QuotaCalibrationEra>,
    pub tier_estimates: Vec<SmartTierEstimate>,
    pub account_breakdowns: Vec<SmartAccountUsageBreakdown>,
}

#[derive(Debug, Clone)]
pub(crate) struct CalibrationAccountMeta {
    pub account_id: String,
    pub email: String,
    pub created_at: i64,
    pub tier_hint: Option<String>,
    pub subscription_tier: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct AccountObservationSeries {
    pub weekly: Vec<(i64, i32, Option<i64>)>,
    pub h5: Vec<(i64, i32, Option<i64>)>,
    pub third_party: Vec<(i64, i32, Option<i64>)>,
}

#[derive(Debug, Clone)]
struct CalibrationAccountInfo {
    account_id: String,
    email: String,
    tier: String,
    subscription_tier: Option<String>,
    weekly_remaining: Option<i32>,
    weekly_reset_at: Option<i64>,
    h5_remaining: Option<i32>,
    h5_reset_at: Option<i64>,
    third_party_remaining: Option<i32>,
    third_party_reset_at: Option<i64>,
    latest_observed_at: i64,
}

#[derive(Debug, Clone)]
struct ResetEventInternal {
    event_start_ms: i64,
    event_end_ms: i64,
    buffer_start_ms: i64,
    account_count: usize,
}

#[derive(Debug, Clone)]
struct EraWindowSpec {
    id: String,
    index: usize,
    is_current: bool,
    start_ms: i64,
    end_ms: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct CalibrationTurnItem<'a> {
    pub root_dir: &'a std::path::Path,
    pub group: &'a ResolvedTurnGroup,
}

#[inline]
fn round_usd_2(val: f64) -> f64 {
    if !val.is_finite() || val <= 0.0 {
        0.0
    } else {
        (val * 100.0).round() / 100.0
    }
}

#[inline]
fn round_usd_4(val: f64) -> f64 {
    if !val.is_finite() || val <= 0.0 {
        0.0
    } else {
        (val * 10_000.0).round() / 10_000.0
    }
}

#[inline]
fn round_ratio_2(val: f64) -> f64 {
    if !val.is_finite() {
        0.0
    } else {
        (val * 100.0).round() / 100.0
    }
}

fn normalize_tier_hint(subscription_tier: Option<&str>, tier_id: Option<&str>) -> Option<String> {
    for raw in [subscription_tier, tier_id].into_iter().flatten() {
        let lower = raw.trim().to_ascii_lowercase();
        if lower.is_empty() || lower == "unknown" {
            continue;
        }
        if lower.contains("ultra") {
            return Some("ultra".to_string());
        }
        if lower.contains("pro") {
            return Some("pro".to_string());
        }
        if lower.contains("free") {
            return Some("free".to_string());
        }
    }
    None
}

fn classify_account_tier(meta: &CalibrationAccountMeta) -> String {
    meta.tier_hint
        .clone()
        .unwrap_or_else(|| "unknown".to_string())
}

fn is_third_party_model(model_id: &str) -> bool {
    let lower = model_id.trim().to_ascii_lowercase();
    lower.starts_with("claude-") || lower == "gpt-oss-120b-medium"
}

fn is_gemini_pool_model(model_id: &str) -> bool {
    let lower = model_id.trim().to_ascii_lowercase();
    !is_third_party_model(&lower)
        && (lower.starts_with("gemini-") || lower.contains("orchestrator"))
}

/// Drops single-point 100% glitch spikes when the series median is below 95%
/// and both adjacent observations are below 95%.
fn clean_spike_points(pts: &[(i64, i32, Option<i64>)]) -> Vec<(i64, i32, Option<i64>)> {
    if pts.len() < 5 {
        return pts.to_vec();
    }
    let mut vals: Vec<i32> = pts.iter().map(|p| p.1).collect();
    vals.sort_unstable();
    let median = vals[vals.len() / 2];
    if median >= 95 {
        return pts.to_vec();
    }

    let mut cleaned = Vec::with_capacity(pts.len());
    for (idx, &pt) in pts.iter().enumerate() {
        if pt.1 >= 99 && idx > 0 && idx + 1 < pts.len() {
            let prev = pts[idx - 1];
            let next = pts[idx + 1];
            let same_reset_cycle = match (prev.2, pt.2) {
                (Some(prev_rst), Some(cur_rst)) => {
                    (cur_rst - prev_rst).abs() <= RESET_TIME_JUMP_THRESHOLD_MS
                }
                _ => true,
            };
            if same_reset_cycle && prev.1 < 95 && next.1 < 95 {
                continue;
            }
        }
        cleaned.push(pt);
    }
    cleaned
}

fn detect_reset_events(
    account_ids: &[String],
    obs_by_acc: &HashMap<String, AccountObservationSeries>,
    min_accounts: usize,
) -> Vec<ResetEventInternal> {
    let mut transitions: Vec<(i64, &str)> = Vec::new();

    for aid in account_ids {
        let Some(series) = obs_by_acc.get(aid) else {
            continue;
        };
        let pts = clean_spike_points(&series.weekly);
        if pts.len() < 2 {
            continue;
        }
        let (_, mut prev_rem, mut prev_rst) = pts[0];
        for &(ts, rem, rst) in &pts[1..] {
            let rst_jump = rst
                .zip(prev_rst)
                .is_some_and(|(cur, prev)| cur - prev > RESET_TIME_JUMP_THRESHOLD_MS);
            let rem_jump = rem - prev_rem >= RESET_REM_JUMP_THRESHOLD_PCT;
            if rst_jump && rem_jump {
                transitions.push((ts, aid.as_str()));
            }
            if rst.is_some() {
                prev_rst = rst;
            }
            prev_rem = rem;
        }
    }

    if transitions.is_empty() {
        return Vec::new();
    }
    transitions.sort_by_key(|item| item.0);

    let mut clusters: Vec<Vec<(i64, &str)>> = Vec::new();
    for item in transitions {
        match clusters.last_mut() {
            Some(last)
                if last
                    .last()
                    .is_some_and(|prev| item.0 - prev.0 <= RESET_CLUSTER_WINDOW_MS) =>
            {
                last.push(item);
            }
            _ => clusters.push(vec![item]),
        }
    }

    let required = min_accounts.max(1);
    let mut events = Vec::new();
    for cluster in clusters {
        let unique_accounts: HashSet<&str> = cluster.iter().map(|x| x.1).collect();
        if unique_accounts.len() >= required {
            let t_min = cluster.iter().map(|x| x.0).min().unwrap_or(0);
            let t_max = cluster.iter().map(|x| x.0).max().unwrap_or(0);
            events.push(ResetEventInternal {
                event_start_ms: t_min,
                event_end_ms: t_max,
                buffer_start_ms: t_min.saturating_sub(ERA_PRE_BUFFER_MS),
                account_count: unique_accounts.len(),
            });
        }
    }
    events
}

fn build_eras(
    account_ids: &[String],
    obs_by_acc: &HashMap<String, AccountObservationSeries>,
    reset_events: &[ResetEventInternal],
    now_ms: i64,
) -> Vec<EraWindowSpec> {
    let mut first_ts: Option<i64> = None;
    let mut last_ts: Option<i64> = None;
    for aid in account_ids {
        if let Some(series) = obs_by_acc.get(aid) {
            for pt in &series.weekly {
                first_ts = Some(first_ts.map_or(pt.0, |v| v.min(pt.0)));
                last_ts = Some(last_ts.map_or(pt.0, |v| v.max(pt.0)));
            }
        }
    }

    let Some(t_first) = first_ts else {
        return Vec::new();
    };
    let t_last = last_ts
        .unwrap_or(t_first)
        .max(now_ms)
        .saturating_add(60_000);

    let mut eras = Vec::with_capacity(reset_events.len() + 1);
    let mut cur_start = t_first;
    for (idx, ev) in reset_events.iter().enumerate() {
        let era_idx = idx + 1;
        let end = ev.buffer_start_ms.max(cur_start);
        eras.push(EraWindowSpec {
            id: format!("era-{era_idx}"),
            index: era_idx,
            is_current: false,
            start_ms: cur_start,
            end_ms: end,
        });
        cur_start = ev.event_start_ms;
    }

    let final_idx = reset_events.len() + 1;
    eras.push(EraWindowSpec {
        id: format!("era-{final_idx}"),
        index: final_idx,
        is_current: true,
        start_ms: cur_start,
        end_ms: t_last.max(cur_start.saturating_add(1)),
    });
    eras
}

/// Groups observations by rounded `reset_at` bucket and accumulates monotonic floor drops,
/// ignoring small ±1% rounding bounces and single-point spikes.
fn calc_series_drop(
    pts: &[(i64, i32, Option<i64>)],
    bucket_sec: i64,
    min_pts_per_bucket: usize,
    allow_short_slice: bool,
) -> i64 {
    if pts.is_empty() {
        return 0;
    }

    let mut by_bucket: HashMap<i64, Vec<(i64, i32, Option<i64>)>> = HashMap::new();
    for &pt in pts {
        let bkey =
            pt.2.map(|rst| ((rst as f64 / 1000.0) / bucket_sec as f64).round() as i64 * bucket_sec)
                .unwrap_or(0);
        by_bucket.entry(bkey).or_default().push(pt);
    }

    let mut ordered_buckets: Vec<Vec<(i64, i32, Option<i64>)>> = by_bucket.into_values().collect();
    ordered_buckets.sort_by_key(|b| b.first().map_or(0, |pt| pt.0));

    let mut total_drop = 0i64;
    for bucket in ordered_buckets {
        let cleaned = clean_spike_points(&bucket);
        if cleaned.len() < min_pts_per_bucket && !allow_short_slice {
            continue;
        }
        if cleaned.len() < 2 {
            continue;
        }
        let mut floor = cleaned[0].1;
        for &(_, rem, _) in &cleaned[1..] {
            if rem < floor {
                total_drop += i64::from(floor - rem);
                floor = rem;
            }
        }
    }
    total_drop
}

fn filter_window_pts(
    pts: &[(i64, i32, Option<i64>)],
    t0_ms: i64,
    t1_ms: i64,
) -> Vec<(i64, i32, Option<i64>)> {
    pts.iter()
        .copied()
        .filter(|pt| pt.0 >= t0_ms && pt.0 <= t1_ms)
        .collect()
}

fn slice_window_turns<'b, 'a>(
    sorted_turns: &'b [&'b CalibrationTurnItem<'a>],
    t0_ms: i64,
    t1_ms: i64,
) -> &'b [&'b CalibrationTurnItem<'a>] {
    if t1_ms < t0_ms {
        return &[];
    }
    let start = sorted_turns.partition_point(|item| item.group.max_ts_ms.unwrap_or(0) < t0_ms);
    let end = sorted_turns.partition_point(|item| item.group.max_ts_ms.unwrap_or(0) <= t1_ms);
    &sorted_turns[start..end]
}

fn should_use_attributed_turns(
    spans: &account_usage_attribution::Spans,
    window_turns: &[&CalibrationTurnItem<'_>],
) -> bool {
    if spans.is_empty() || window_turns.is_empty() {
        return false;
    }
    let mut source_cache: HashMap<&std::path::Path, Option<&[account_usage_attribution::Span]>> =
        HashMap::new();
    let mut total = 0usize;
    let mut attributed = 0usize;

    for item in window_turns {
        let Some(to) = item.group.max_ts_ms else {
            continue;
        };
        total += 1;
        let root_spans = source_cache.entry(item.root_dir).or_insert_with(|| {
            account_usage_attribution::source_key(PLATFORM, item.root_dir)
                .and_then(|k| spans.get(&k).map(Vec::as_slice))
        });
        let Some(root_spans) = root_spans else {
            continue;
        };
        let from = if item.group.exact_turn_count + item.group.estimated_turn_count > 1 {
            to.div_euclid(60_000) * 60_000
        } else {
            to
        };
        if account_usage_attribution::owner_at(root_spans, from, to).is_some() {
            attributed += 1;
        }
    }

    total > 0 && attributed.saturating_mul(2) >= total
}

fn out_of_scope_accounts_dropped_in_window(
    all_accounts: &[CalibrationAccountInfo],
    scoped_id_set: &HashSet<&str>,
    obs_by_acc: &HashMap<String, AccountObservationSeries>,
    t0_ms: i64,
    t1_ms: i64,
    allow_short: bool,
) -> bool {
    for acc in all_accounts {
        if scoped_id_set.contains(acc.account_id.as_str()) {
            continue;
        }
        let Some(series) = obs_by_acc.get(&acc.account_id) else {
            continue;
        };
        let w_pts = filter_window_pts(&series.weekly, t0_ms, t1_ms);
        if calc_series_drop(&w_pts, WEEKLY_BUCKET_SEC, 4, allow_short) > 0 {
            return true;
        }
        let h5_pts = filter_window_pts(&series.h5, t0_ms, t1_ms);
        if calc_series_drop(&h5_pts, H5_BUCKET_SEC, 3, allow_short) > 0 {
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn analyze_window(
    id: String,
    index: usize,
    is_current: bool,
    t0_ms: i64,
    t1_ms: i64,
    now_ms: i64,
    all_accounts: &[CalibrationAccountInfo],
    scoped_accounts: &[CalibrationAccountInfo],
    obs_by_acc: &HashMap<String, AccountObservationSeries>,
    window_turns: &[&CalibrationTurnItem<'_>],
    attribution_spans: Option<&account_usage_attribution::Spans>,
) -> QuotaCalibrationEra {
    let span_hours = ((t1_ms - t0_ms).max(1) as f64 / 3_600_000.0).max(0.1);
    let allow_short = span_hours <= 24.0;

    let mut tot_wk = 0i64;
    let mut tot_5h = 0i64;
    let mut tot_3p = 0i64;
    let mut per_account = Vec::with_capacity(scoped_accounts.len());
    let scoped_id_set: HashSet<&str> = scoped_accounts
        .iter()
        .map(|acc| acc.account_id.as_str())
        .collect();

    for acc in scoped_accounts {
        let series = obs_by_acc.get(&acc.account_id);
        let w_pts = series
            .map(|s| filter_window_pts(&s.weekly, t0_ms, t1_ms))
            .unwrap_or_default();
        let h5_pts = series
            .map(|s| filter_window_pts(&s.h5, t0_ms, t1_ms))
            .unwrap_or_default();
        let p3_pts = series
            .map(|s| filter_window_pts(&s.third_party, t0_ms, t1_ms))
            .unwrap_or_default();

        let dw = calc_series_drop(&w_pts, WEEKLY_BUCKET_SEC, 4, allow_short);
        let d5 = calc_series_drop(&h5_pts, H5_BUCKET_SEC, 3, allow_short);
        let d3 = calc_series_drop(&p3_pts, WEEKLY_BUCKET_SEC, 4, allow_short);

        tot_wk += dw;
        tot_5h += d5;
        tot_3p += d3;

        per_account.push(QuotaCalibrationAccountDrop {
            account_id: acc.account_id.clone(),
            email: acc.email.clone(),
            tier: acc.tier.clone(),
            subscription_tier: acc.subscription_tier.clone(),
            weekly_drop: dw,
            h5_drop: d5,
            third_party_drop: d3,
            start_weekly: w_pts.first().map(|p| p.1),
            end_weekly: w_pts.last().map(|p| p.1),
            start_5h: h5_pts.first().map(|p| p.1),
            end_5h: h5_pts.last().map(|p| p.1),
        });
    }

    let mut gemini_turns = 0u64;
    let mut third_party_turns = 0u64;
    let mut total_inp = 0u64;
    let mut total_out = 0u64;
    let mut total_cr = 0u64;
    let mut total_cw = 0u64;
    let mut gemini_cost_usd = 0.0f64;
    let mut third_party_cost_usd = 0.0f64;

    struct ModelAgg {
        display_name: String,
        turns: u64,
        total_tokens: u64,
        cost_usd: f64,
    }
    let mut by_model_map: BTreeMap<String, ModelAgg> = BTreeMap::new();
    let mut source_cache: HashMap<&std::path::Path, Option<&[account_usage_attribution::Span]>> =
        HashMap::new();

    for item in window_turns {
        let g = item.group;
        let Some(to) = g.max_ts_ms else {
            continue;
        };
        if let Some(spans) = attribution_spans {
            let root_spans = source_cache.entry(item.root_dir).or_insert_with(|| {
                account_usage_attribution::source_key(PLATFORM, item.root_dir)
                    .and_then(|k| spans.get(&k).map(Vec::as_slice))
            });
            let Some(root_spans) = root_spans else {
                continue;
            };
            let from = if g.exact_turn_count + g.estimated_turn_count > 1 {
                to.div_euclid(60_000) * 60_000
            } else {
                to
            };
            let Some(owner) = account_usage_attribution::owner_at(root_spans, from, to) else {
                continue;
            };
            if !scoped_id_set.contains(owner) {
                continue;
            }
        }

        let (cost_usd, _) = estimate_exact_cost_usd_at(&g.model_id, &g.exact, g.max_ts_ms);
        let turn_count = g.exact_turn_count as u64;

        if is_third_party_model(&g.model_id) {
            third_party_turns += turn_count;
            third_party_cost_usd += cost_usd;
            continue;
        }
        if !is_gemini_pool_model(&g.model_id) {
            continue;
        }

        let combined_out = g
            .exact
            .output_tokens
            .saturating_add(g.exact.thinking_tokens);
        let tok_sum = g
            .exact
            .input_tokens
            .saturating_add(combined_out)
            .saturating_add(g.exact.cache_read_tokens)
            .saturating_add(g.exact.cache_write_tokens);

        gemini_turns += turn_count;
        total_inp = total_inp.saturating_add(g.exact.input_tokens);
        total_out = total_out.saturating_add(combined_out);
        total_cr = total_cr.saturating_add(g.exact.cache_read_tokens);
        total_cw = total_cw.saturating_add(g.exact.cache_write_tokens);
        gemini_cost_usd += cost_usd;

        let entry = by_model_map
            .entry(g.model_id.clone())
            .or_insert_with(|| ModelAgg {
                display_name: if g.model_display_name.is_empty() {
                    format_model_display_name(&g.model_id)
                } else {
                    g.model_display_name.clone()
                },
                turns: 0,
                total_tokens: 0,
                cost_usd: 0.0,
            });
        entry.turns += turn_count;
        entry.total_tokens = entry.total_tokens.saturating_add(tok_sum);
        entry.cost_usd += cost_usd;
    }

    let total_tokens = total_inp
        .saturating_add(total_out)
        .saturating_add(total_cr)
        .saturating_add(total_cw);
    let cache_denom = total_cr.saturating_add(total_inp);
    let cache_hit_pct = if cache_denom > 0 {
        round_ratio_2(total_cr as f64 / cache_denom as f64 * 100.0)
    } else {
        0.0
    };

    // Prevent unattributed local_pool spend from inflating a single-account or subset-tier
    // capacity estimate when out-of-scope accounts also consumed quota in this window.
    let cross_account_contaminated = attribution_spans.is_none()
        && out_of_scope_accounts_dropped_in_window(
            all_accounts,
            &scoped_id_set,
            obs_by_acc,
            t0_ms,
            t1_ms,
            allow_short,
        );

    let est_weekly_usd = (!cross_account_contaminated && tot_wk > 0)
        .then(|| round_usd_2(gemini_cost_usd / tot_wk as f64 * 100.0));
    let est_5h_usd = (!cross_account_contaminated && tot_5h > 0)
        .then(|| round_usd_2(gemini_cost_usd / tot_5h as f64 * 100.0));
    let ratio_5h_to_weekly =
        (tot_wk > 0 && tot_5h > 0).then(|| round_ratio_2(tot_5h as f64 / tot_wk as f64));
    let proj_weekly_from_5h_usd = est_5h_usd.map(|v| round_usd_2(v * 4.0));

    let best_weekly_usd = if cross_account_contaminated {
        None
    } else if tot_wk >= 10 {
        est_weekly_usd
    } else if tot_5h >= 15 {
        proj_weekly_from_5h_usd
    } else {
        est_weekly_usd
    };
    let best_5h_usd = if cross_account_contaminated {
        None
    } else {
        est_5h_usd.or_else(|| est_weekly_usd.map(|v| round_usd_2(v / 4.0)))
    };

    let (w_in, w_out, w_cr, w_cw, mix_is_observed) = if total_tokens >= MIN_OBSERVED_MIX_TOKENS {
        let denom = total_tokens as f64;
        (
            total_inp as f64 / denom,
            total_out as f64 / denom,
            total_cr as f64 / denom,
            total_cw as f64 / denom,
            true,
        )
    } else {
        (0.09, 0.01, 0.90, 0.0, false)
    };

    // Current cycles convert USD capacity & remaining quota into tokens using today's active
    // pricing (`now_ms`), while closed historical cycles reflect their historical window rate.
    let pricing_ref_ts = if is_current {
        now_ms
    } else {
        t0_ms + (t1_ms.min(now_ms).saturating_sub(t0_ms)) / 2
    };
    let rem_weekly_factor: f64 = scoped_accounts
        .iter()
        .filter_map(|acc| acc.weekly_remaining)
        .map(|rem| f64::from(rem.clamp(0, 100)) / 100.0)
        .sum();
    let rem_5h_factor: f64 = scoped_accounts
        .iter()
        .filter_map(|acc| acc.h5_remaining)
        .map(|rem| f64::from(rem.clamp(0, 100)) / 100.0)
        .sum();
    let has_weekly_rem = scoped_accounts
        .iter()
        .any(|acc| acc.weekly_remaining.is_some());
    let has_h5_rem = scoped_accounts.iter().any(|acc| acc.h5_remaining.is_some());

    let model_capacities = [
        ("gemini-4-hydrogen", "Gemini 4 Hydrogen"),
        ("gemini-4-helium", "Gemini Helium"),
        ("gemini-4-neon", "Gemini 4 Neon"),
        ("gemini-4-carbon", "Gemini 4 Carbon"),
    ]
    .into_iter()
    .map(|(model_id, display_name)| {
        let rate = resolve_model_pricing_at(model_id, Some(pricing_ref_ts));
        let blended = w_in * rate.input_usd_per_million
            + w_out * rate.output_usd_per_million
            + w_cr * rate.cache_read_usd_per_million
            + w_cw * rate.cache_write_usd_per_million;
        let weekly_tokens = best_weekly_usd
            .filter(|_| blended > 0.0)
            .map(|usd| (usd / blended) * 1_000_000.0);
        let h5_tokens = best_5h_usd
            .filter(|_| blended > 0.0)
            .map(|usd| (usd / blended) * 1_000_000.0);
        let estimated_remaining_weekly_tokens = if is_current && has_weekly_rem {
            weekly_tokens.map(|tok| tok * rem_weekly_factor)
        } else {
            None
        };
        let estimated_remaining_h5_tokens = if is_current && has_h5_rem {
            h5_tokens.map(|tok| tok * rem_5h_factor)
        } else {
            None
        };
        QuotaModelCapacity {
            model_id: model_id.to_string(),
            display_name: display_name.to_string(),
            blended_usd_per_million: round_usd_4(blended),
            weekly_tokens,
            h5_tokens,
            estimated_remaining_weekly_tokens,
            estimated_remaining_h5_tokens,
        }
    })
    .collect();

    let mut by_model: Vec<QuotaCalibrationModelBreakdown> = by_model_map
        .into_iter()
        .map(|(model_id, agg)| QuotaCalibrationModelBreakdown {
            model_id,
            display_name: agg.display_name,
            turns: agg.turns,
            total_tokens: agg.total_tokens,
            cost_usd: round_usd_2(agg.cost_usd),
        })
        .collect();
    by_model.sort_by(|a, b| {
        b.cost_usd
            .partial_cmp(&a.cost_usd)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.total_tokens.cmp(&a.total_tokens))
            .then_with(|| a.model_id.cmp(&b.model_id))
    });

    let confidence = if cross_account_contaminated {
        "low"
    } else if tot_wk >= 40 {
        "high"
    } else if tot_wk >= 10 || tot_5h >= 40 {
        "medium"
    } else {
        "low"
    }
    .to_string();

    QuotaCalibrationEra {
        id,
        index,
        is_current,
        start_ms: t0_ms,
        end_ms: t1_ms,
        weekly_drop: tot_wk,
        h5_drop: tot_5h,
        third_party_drop: tot_3p,
        ratio_5h_to_weekly,
        gemini_turns,
        third_party_turns,
        total_tokens,
        input_tokens: total_inp,
        output_tokens: total_out,
        cache_read_tokens: total_cr,
        cache_write_tokens: total_cw,
        cache_hit_pct,
        gemini_cost_usd: round_usd_2(gemini_cost_usd),
        third_party_cost_usd: round_usd_2(third_party_cost_usd),
        est_weekly_usd,
        est_5h_usd,
        proj_weekly_from_5h_usd,
        best_weekly_usd,
        best_5h_usd,
        mix_is_observed,
        confidence,
        model_capacities,
        by_model,
        per_account,
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ActiveAccountHint {
    pub account_id: String,
    pub since_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct DropSession {
    pub start_ms: i64,
    pub end_ms: i64,
    pub drop_pct: i64,
    pub is_ceiling_jitter: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct AccountFallbackAttribution {
    sessions_by_acc: HashMap<String, Vec<DropSession>>,
    active_hint: Option<ActiveAccountHint>,
    startup_gap: Option<std::ops::Range<i64>>,
}

impl AccountFallbackAttribution {
    pub(crate) fn resolve_owner(&self, ts_ms: i64) -> Option<&str> {
        resolve_fallback_turn_owner(
            ts_ms,
            &self.sessions_by_acc,
            self.active_hint.as_ref(),
            self.startup_gap.as_ref(),
        )
    }
}

fn load_active_account_hint(
    accounts_meta: &[CalibrationAccountMeta],
) -> Option<ActiveAccountHint> {
    let current_id = account::get_current_account_id().ok().flatten();
    let file_info: Option<(String, Option<i64>)> = account::get_data_dir()
        .ok()
        .and_then(|dir| std::fs::read_to_string(dir.join("current_account.json")).ok())
        .and_then(|content| serde_json::from_str::<serde_json::Value>(&content).ok())
        .and_then(|val| {
            let email = val.get("email")?.as_str()?.trim().to_string();
            if email.is_empty() {
                return None;
            }
            let updated_ms = val
                .get("updated_at")
                .and_then(|v| v.as_i64())
                .filter(|&ts| ts > 0)
                .map(|sec| sec.saturating_mul(1_000));
            Some((email, updated_ms))
        });

    if let Some(aid) = current_id {
        let matched_email = accounts_meta
            .iter()
            .find(|m| m.account_id == aid)
            .map(|m| m.email.as_str());
        let since_ms = file_info.as_ref().and_then(|(email, updated_ms)| {
            if matched_email.is_some_and(|m_email| m_email.eq_ignore_ascii_case(email)) {
                *updated_ms
            } else {
                None
            }
        });
        return Some(ActiveAccountHint {
            account_id: aid,
            since_ms,
        });
    }

    let (email, since_ms) = file_info?;
    let mut candidates = accounts_meta.iter().filter(|m| m.email.eq_ignore_ascii_case(&email));
    let aid = candidates.next()?.account_id.clone();
    if candidates.next().is_some() {
        return None;
    }
    Some(ActiveAccountHint {
        account_id: aid,
        since_ms,
    })
}

fn merge_drop_sessions(mut raw: Vec<(i64, i64, i64, i32, i32)>, merge_gap_ms: i64) -> Vec<DropSession> {
    raw.sort_by_key(|x| x.0);
    let mut merged: Vec<(i64, i64, i64, i32, i32)> = Vec::new();
    for (a, b, d, start_rem, end_rem) in raw {
        if let Some(last) = merged.last_mut() {
            if a <= last.1.saturating_add(merge_gap_ms) {
                last.1 = last.1.max(b);
                last.2 += d;
                last.3 = last.3.max(start_rem);
                last.4 = last.4.min(end_rem);
                continue;
            }
        }
        merged.push((a, b, d, start_rem, end_rem));
    }
    merged
        .into_iter()
        .map(|(start_ms, end_ms, drop_pct, max_start_rem, min_end_rem)| DropSession {
            start_ms,
            end_ms,
            drop_pct,
            is_ceiling_jitter: drop_pct <= 2 && min_end_rem >= 98 && max_start_rem >= 99,
        })
        .collect()
}

fn has_other_real_drop_near(
    sessions_by_acc: &HashMap<String, Vec<DropSession>>,
    exclude_account_id: &str,
    ts_ms: i64,
    margin_ms: i64,
) -> bool {
    for (aid, sess) in sessions_by_acc {
        if aid == exclude_account_id {
            continue;
        }
        let idx = sess.partition_point(|s| s.end_ms.saturating_add(margin_ms) < ts_ms);
        if sess[idx..].iter()
            .take_while(|s| s.start_ms.saturating_sub(margin_ms) <= ts_ms)
            .any(|s| !s.is_ceiling_jitter)
        {
            return true;
        }
    }
    false
}

// Only a first sample below full in the current 5h cycle is evidence of a
// startup gap. An older weekly debit says nothing about this cycle.
fn startup_gap(
    hint: Option<&ActiveAccountHint>,
    observations: &HashMap<String, AccountObservationSeries>,
    now_ms: i64,
) -> Option<std::ops::Range<i64>> {
    let hint = hint?;
    let points = &observations.get(&hint.account_id)?.h5;
    let reset = points.last()?.2?;
    let start = reset.checked_sub(5 * 3_600_000)?;
    if !(start..reset).contains(&now_ms) {
        return None;
    }
    let first = points.get(points.partition_point(|p| p.0 < start))?;
    let from = start.max(hint.since_ms?);
    (first.2 == Some(reset) && first.1 < 100 && from < first.0 && first.0 <= now_ms)
        .then_some(from..first.0)
}

fn resolve_fallback_turn_owner<'a>(
    ts_ms: i64,
    sessions_by_acc: &'a HashMap<String, Vec<DropSession>>,
    active_hint: Option<&'a ActiveAccountHint>,
    startup_gap: Option<&std::ops::Range<i64>>,
) -> Option<&'a str> {
    const SESSION_PAD_MS: i64 = 60_000;
    const OTHER_REAL_DROP_MARGIN_MS: i64 = 30 * 60_000;

    // Subscription tier alone cannot establish that a pool is shared. Use the
    // same observed drop evidence on both screens, without allocating per turn.
    let mut best = None;
    let mut largest = 0;
    let mut jitter = None;
    let mut jitter_count = 0;
    for (aid, sessions) in sessions_by_acc {
        let idx = sessions.partition_point(|s| s.end_ms.saturating_add(SESSION_PAD_MS) < ts_ms);
        let Some(s) = sessions.get(idx) else { continue };
        if ts_ms < s.start_ms.saturating_sub(SESSION_PAD_MS) {
            continue;
        }
        if s.is_ceiling_jitter {
            jitter = Some(aid.as_str());
            jitter_count += 1;
        } else if active_hint.is_some_and(|h| h.account_id == *aid && h.since_ms.is_some_and(|t| t <= ts_ms)) {
            return Some(aid.as_str());
        } else if s.drop_pct > largest {
            largest = s.drop_pct;
            best = Some(aid.as_str());
        } else if s.drop_pct == largest {
            best = None;
        }
    }
    if largest > 0 {
        return best;
    }
    if let (Some(hint), Some(gap)) = (active_hint, startup_gap) {
        if gap.contains(&ts_ms)
            && !has_other_real_drop_near(sessions_by_acc, &hint.account_id, ts_ms, OTHER_REAL_DROP_MARGIN_MS)
        {
            return Some(hint.account_id.as_str());
        }
    }
    jitter.filter(|_| jitter_count == 1)
}

fn resolve_effective_weekly_start_ms(
    acc: &CalibrationAccountInfo,
    obs: Option<&AccountObservationSeries>,
    h5_start: i64,
    last_7d_start_ms: i64,
) -> i64 {
    const MAX_TIGHT_REFILL_GAP_MS: i64 = 2 * 3_600_000;

    let mut wk_start = acc
        .weekly_reset_at
        .map(|rst| rst.saturating_sub(7 * 86_400_000))
        .or_else(|| {
            let s = obs?;
            let last = s.weekly.last()?;
            let rst = last.2?;
            s.weekly
                .iter()
                .find(|p| p.2.is_some_and(|r| (r - rst).abs() <= WEEKLY_BUCKET_SEC * 1_000))
                .map(|p| p.0)
        })
        .unwrap_or(last_7d_start_ms);

    // Handle server-side mid-cycle weekly quota refills (e.g. global top-up/reset where
    // `remaining` jumps by >= 20% while `reset_at` stays unchanged): advance `wk_start`
    // past the refill so pre-refill spend is not mixed into the post-refill pool usage.
    if let Some(s) = obs {
        let cycle_pts: Vec<(i64, i32, Option<i64>)> = s
            .weekly
            .iter()
            .copied()
            .filter(|p| {
                p.0 >= wk_start
                    && match (acc.weekly_reset_at, p.2) {
                        (Some(target), Some(r)) => (r - target).abs() <= WEEKLY_BUCKET_SEC * 1_000,
                        _ => true,
                    }
            })
            .collect();
        let cleaned = clean_spike_points(&cycle_pts);
        for pair in cleaned.windows(2) {
            let (t0, r0, _) = pair[0];
            let (t1, r1, _) = pair[1];
            if r1 - r0 >= RESET_REM_JUMP_THRESHOLD_PCT {
                let candidate = if t1.saturating_sub(t0) <= MAX_TIGHT_REFILL_GAP_MS {
                    t1
                } else {
                    h5_start.min(t1).max(t0)
                };
                wk_start = wk_start.max(candidate);
            }
        }
    }

    wk_start.min(h5_start)
}

fn compute_tier_smart_estimates_and_breakdowns(
    all_accounts: &[CalibrationAccountInfo],
    obs_by_acc: &HashMap<String, AccountObservationSeries>,
    sorted_turns: &[&CalibrationTurnItem<'_>],
    spans: Option<&account_usage_attribution::Spans>,
    active_account_hint: Option<&ActiveAccountHint>,
    since_ms: Option<i64>,
    until_ms: Option<i64>,
    now_ms: i64,
) -> (Vec<SmartTierEstimate>, Vec<SmartAccountUsageBreakdown>) {
    const DEFAULT_SMART_LOOKBACK_DAYS: u32 = 14;
    const BUCKET_MS: i64 = 3_600_000;
    const MAX_STEP_GAP_MS: i64 = 3_600_000;
    const SESSION_MERGE_GAP_MS: i64 = 15 * 60_000;

    let raw_start = since_ms.unwrap_or_else(|| {
        now_ms.saturating_sub(i64::from(DEFAULT_SMART_LOOKBACK_DAYS) * 86_400_000)
    });
    let raw_end = until_ms
        .unwrap_or(now_ms)
        .min(now_ms.saturating_add(60_000));
    let (lookback_start_ms, lookback_end_ms) = if raw_end > raw_start {
        (raw_start, raw_end)
    } else {
        (
            raw_end.saturating_sub(86_400_000),
            raw_end.max(raw_start.saturating_add(60_000)),
        )
    };
    let sample_window_days = (((lookback_end_ms - lookback_start_ms) as f64) / 86_400_000.0)
        .ceil()
        .clamp(1.0, 365.0) as u32;
    let last_7d_start_ms = now_ms.saturating_sub(7 * 86_400_000);

    // 1. Collect clean drop steps for each account in the 14d lookback window.
    #[derive(Clone)]
    struct DropStep {
        start_ms: i64,
        end_ms: i64,
        account_id: String,
        tier: String,
        delta: i64,
        start_rem: i32,
        end_rem: i32,
    }

    let mut steps_5h: Vec<DropStep> = Vec::new();
    let mut steps_wk: Vec<DropStep> = Vec::new();
    let mut acc_bucket_5h: HashMap<(String, i64), i64> = HashMap::new();
    let mut acc_bucket_wk: HashMap<(String, i64), i64> = HashMap::new();
    let mut tier_bucket_5h: HashMap<(String, i64), i64> = HashMap::new();
    let mut tier_bucket_wk: HashMap<(String, i64), i64> = HashMap::new();
    let mut tier_clean_5h: HashMap<String, i64> = HashMap::new();
    let mut tier_clean_wk: HashMap<String, i64> = HashMap::new();
    let mut tier_window_ratios: HashMap<String, Vec<f64>> = HashMap::new();

    // Helper: accumulate strictly monotonic-floor drops per reset bucket so server ±1%
    // rounding jitter (e.g. 92% -> 91% -> 92% -> 91%) is NEVER double-counted in 1h buckets.
    let record_monotonic_drops = |pts: &[(i64, i32, Option<i64>)],
                                      bucket_sec: i64,
                                      acc_id: &str,
                                      tier: &str,
                                      acc_map: &mut HashMap<(String, i64), i64>,
                                      tier_map: &mut HashMap<(String, i64), i64>,
                                      steps_out: &mut Vec<DropStep>|
     -> Vec<(i64, i64, i64)> {
        let mut by_rst: HashMap<i64, Vec<(i64, i32, Option<i64>)>> = HashMap::new();
        for &pt in pts {
            let bkey = pt
                .2
                .map(|rst| ((rst as f64 / 1000.0) / bucket_sec as f64).round() as i64 * bucket_sec)
                .unwrap_or(0);
            by_rst.entry(bkey).or_default().push(pt);
        }
        let mut ordered: Vec<Vec<(i64, i32, Option<i64>)>> = by_rst.into_values().collect();
        ordered.sort_by_key(|b| b.first().map_or(0, |p| p.0));
        let mut window_summaries = Vec::new();
        for bucket in ordered {
            let cleaned = clean_spike_points(&bucket);
            if cleaned.len() < 2 {
                continue;
            }
            let mut floor = cleaned[0].1;
            let mut prev_ts = cleaned[0].0;
            let mut win_drop = 0i64;
            for &(ts, rem, _) in &cleaned[1..] {
                if rem < floor {
                    let prev_floor = floor;
                    let delta = i64::from(prev_floor - rem);
                    floor = rem;
                    win_drop += delta;
                    if ts >= prev_ts && (ts - prev_ts) <= MAX_STEP_GAP_MS {
                        let bk = ts.div_euclid(BUCKET_MS);
                        *acc_map.entry((acc_id.to_string(), bk)).or_insert(0) += delta;
                        *tier_map.entry((tier.to_string(), bk)).or_insert(0) += delta;
                        steps_out.push(DropStep {
                            start_ms: prev_ts,
                            end_ms: ts,
                            account_id: acc_id.to_string(),
                            tier: tier.to_string(),
                            delta,
                            start_rem: prev_floor,
                            end_rem: rem,
                        });
                    }
                }
                prev_ts = ts;
            }
            if win_drop > 0 {
                window_summaries.push((cleaned[0].0, cleaned[cleaned.len() - 1].0, win_drop));
            }
        }
        window_summaries
    };

    for acc in all_accounts {
        let Some(series) = obs_by_acc.get(&acc.account_id) else {
            continue;
        };
        let w_pts = filter_window_pts(&series.weekly, lookback_start_ms, lookback_end_ms);
        let h5_pts = filter_window_pts(&series.h5, lookback_start_ms, lookback_end_ms);

        let dw_clean = calc_series_drop(&w_pts, WEEKLY_BUCKET_SEC, 3, true);
        let d5_clean = calc_series_drop(&h5_pts, H5_BUCKET_SEC, 3, true);
        *tier_clean_wk.entry(acc.tier.clone()).or_insert(0) += dw_clean;
        *tier_clean_5h.entry(acc.tier.clone()).or_insert(0) += d5_clean;

        let h5_windows = record_monotonic_drops(
            &h5_pts,
            H5_BUCKET_SEC,
            &acc.account_id,
            &acc.tier,
            &mut acc_bucket_5h,
            &mut tier_bucket_5h,
            &mut steps_5h,
        );
        let _ = record_monotonic_drops(
            &w_pts,
            WEEKLY_BUCKET_SEC,
            &acc.account_id,
            &acc.tier,
            &mut acc_bucket_wk,
            &mut tier_bucket_wk,
            &mut steps_wk,
        );

        // Compute true same-window 5h-to-weekly ratio (unaffected by unpolled 5h windows when
        // Cockpit was closed/asleep, where weekly still dropped across the gap).
        if !w_pts.is_empty() {
            for (t0, t1, d5) in h5_windows {
                if d5 < 15 {
                    continue;
                }
                let i0 = w_pts.partition_point(|p| p.0 < t0);
                let i1_end = w_pts.partition_point(|p| p.0 <= t1);
                if i0 < w_pts.len() && i1_end > i0 + 1 {
                    let p0 = w_pts[i0];
                    let p1 = w_pts[i1_end - 1];
                    let same_wk_cycle = match (p0.2, p1.2) {
                        (Some(r0), Some(r1)) => (r1 - r0).abs() <= WEEKLY_BUCKET_SEC * 1_000,
                        _ => true,
                    };
                    if same_wk_cycle && p0.1 > p1.1 {
                        let dw = i64::from(p0.1 - p1.1);
                        if dw >= 3 {
                            tier_window_ratios
                                .entry(acc.tier.clone())
                                .or_default()
                                .push(d5 as f64 / dw as f64);
                        }
                    }
                }
            }
        }
    }

    // 2. Bucket local Gemini spend & observed token mix across the selected window.
    let recent_turns = slice_window_turns(sorted_turns, lookback_start_ms, lookback_end_ms);
    let mut bucket_gemini_spend: HashMap<i64, f64> = HashMap::new();
    let mut global_inp = 0u64;
    let mut global_out = 0u64;
    let mut global_cr = 0u64;
    let mut global_cw = 0u64;

    for item in recent_turns {
        let g = item.group;
        let Some(to) = g.max_ts_ms else {
            continue;
        };
        if !is_gemini_pool_model(&g.model_id) {
            continue;
        }
        let (cost, _) = estimate_exact_cost_usd_at(&g.model_id, &g.exact, Some(to));
        let bk = to.div_euclid(BUCKET_MS);
        *bucket_gemini_spend.entry(bk).or_insert(0.0) += cost;

        let combined_out = g
            .exact
            .output_tokens
            .saturating_add(g.exact.thinking_tokens);
        global_inp = global_inp.saturating_add(g.exact.input_tokens);
        global_out = global_out.saturating_add(combined_out);
        global_cr = global_cr.saturating_add(g.exact.cache_read_tokens);
        global_cw = global_cw.saturating_add(g.exact.cache_write_tokens);
    }

    let global_total_tokens = global_inp
        .saturating_add(global_out)
        .saturating_add(global_cr)
        .saturating_add(global_cw);
    let (w_in, w_out, w_cr, w_cw, mix_is_observed) =
        if global_total_tokens >= MIN_OBSERVED_MIX_TOKENS {
            let denom = global_total_tokens as f64;
            (
                global_inp as f64 / denom,
                global_out as f64 / denom,
                global_cr as f64 / denom,
                global_cw as f64 / denom,
                true,
            )
        } else {
            (0.09, 0.01, 0.90, 0.0, false)
        };
    let cache_denom = global_cr.saturating_add(global_inp);
    // The pricing mix above may use a reference ratio. Only report a measured rate here.
    let global_cache_hit_pct = (cache_denom > 0)
        .then(|| round_ratio_2(global_cr as f64 / cache_denom as f64 * 100.0));

    // 3. Detect remote/shared carpool behavior per account:
    //    If an account drops quota in 1h buckets where local Gemini spend is ~$0 (< $0.05)
    //    AND the adjacent hours (±1h) ALSO have zero local spend (excluding pure boundary lag
    //    when a local session ends right before the hour mark and Cockpit polls minutes later),
    //    someone else (e.g. a family group / carpool) is consuming that account remotely.
    let mut acc_remote_ratio: HashMap<String, f64> = HashMap::new();
    let mut acc_is_carpool: HashMap<String, bool> = HashMap::new();
    for acc in all_accounts {
        let mut total_d = 0i64;
        let mut remote_d = 0i64;
        let mut remote_hours = 0usize;
        let has_nearby_local_spend =
            |bk: i64| -> bool { bucket_gemini_spend.get(&bk).copied().unwrap_or(0.0) >= 0.05 };
        let is_isolated_remote_hour = |bk: i64| -> bool {
            !has_nearby_local_spend(bk)
                && bucket_gemini_spend.get(&(bk - 1)).copied().unwrap_or(0.0) < 0.50
                && bucket_gemini_spend.get(&(bk + 1)).copied().unwrap_or(0.0) < 0.50
        };
        let mut isolated_remote_hours = 0usize;
        for ((aid, bk), &d) in &acc_bucket_5h {
            if aid == &acc.account_id {
                total_d += d;
                if !has_nearby_local_spend(*bk) {
                    remote_d += d;
                    remote_hours += 1;
                    if is_isolated_remote_hour(*bk) {
                        isolated_remote_hours += 1;
                    }
                }
            }
        }
        if total_d == 0 {
            for ((aid, bk), &d) in &acc_bucket_wk {
                if aid == &acc.account_id {
                    total_d += d;
                    if !has_nearby_local_spend(*bk) {
                        remote_d += d;
                        remote_hours += 1;
                        if is_isolated_remote_hour(*bk) {
                            isolated_remote_hours += 1;
                        }
                    }
                }
            }
        }
        let ratio = if total_d > 0 {
            round_ratio_2((remote_d as f64 / total_d as f64) * 100.0) / 100.0
        } else {
            0.0
        };
        let is_shared = acc.tier == "ultra"
            && total_d >= 15
            && remote_d >= 5
            && (isolated_remote_hours >= 1 || remote_hours >= 2)
            && ratio >= 0.12;
        acc_remote_ratio.insert(acc.account_id.clone(), ratio);
        acc_is_carpool.insert(acc.account_id.clone(), is_shared);
    }

    // 4. Build per-tier smart capacity estimates for every present tier (pro, ultra, free).
    let mut tier_estimates: Vec<SmartTierEstimate> = Vec::new();
    let mut tier_capacity_map: HashMap<String, (Option<f64>, Option<f64>)> = HashMap::new();

    for tier_name in ["pro", "ultra", "free"] {
        let tier_accounts: Vec<&CalibrationAccountInfo> = all_accounts
            .iter()
            .filter(|a| a.tier == tier_name)
            .collect();
        if tier_accounts.is_empty() {
            continue;
        }

        let clean_wk = tier_clean_wk.get(tier_name).copied().unwrap_or(0);
        let clean_5h = tier_clean_5h.get(tier_name).copied().unwrap_or(0);
        let ratio_5h_to_weekly = tier_window_ratios
            .get_mut(tier_name)
            .filter(|v| !v.is_empty())
            .map(|v| {
                v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                round_ratio_2(v[v.len() / 2])
            })
            .or_else(|| {
                (clean_wk > 0 && clean_5h > 0)
                    .then(|| round_ratio_2(clean_5h as f64 / clean_wk as f64))
            });
        let effective_ratio = ratio_5h_to_weekly.unwrap_or(4.0).clamp(1.5, 6.0);

        let mut tier_total_drop_5h = 0i64;
        let mut tier_remote_drop_5h = 0i64;
        let mut all_bks: HashSet<i64> = HashSet::new();
        for ((t, bk), &d) in &tier_bucket_5h {
            if t == tier_name {
                all_bks.insert(*bk);
                tier_total_drop_5h += d;
                if bucket_gemini_spend.get(bk).copied().unwrap_or(0.0) < 0.05 {
                    tier_remote_drop_5h += d;
                }
            }
        }
        for ((t, bk), _) in &tier_bucket_wk {
            if t == tier_name {
                all_bks.insert(*bk);
            }
        }

        let remote_drop_ratio = if tier_total_drop_5h > 0 {
            (tier_remote_drop_5h as f64 / tier_total_drop_5h as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let is_shared_pool_detected = tier_accounts
            .iter()
            .any(|a| acc_is_carpool.get(&a.account_id).copied().unwrap_or(false));

        // Compute clean (non-cross-tier-contaminated) 1h buckets for this tier.
        let mut clean_spend = 0.0f64;
        let mut clean_d5 = 0i64;
        let mut clean_dw = 0i64;
        let mut pure_5h_rates: Vec<(f64, f64, i64)> = Vec::new();
        let mut pure_wk_rates: Vec<(f64, f64, i64)> = Vec::new();

        for &bk in &all_bks {
            let sp = bucket_gemini_spend.get(&bk).copied().unwrap_or(0.0);
            if sp < 0.05 {
                continue;
            }
            let d5 = tier_bucket_5h
                .get(&(tier_name.to_string(), bk))
                .copied()
                .unwrap_or(0);
            let dw = tier_bucket_wk
                .get(&(tier_name.to_string(), bk))
                .copied()
                .unwrap_or(0);
            if d5 == 0 && dw == 0 {
                continue;
            }

            // Sum drops in OTHER tiers in this same 1h bucket.
            // Ignore tiny background drops (<= 3% 5h) from a known shared-carpool Ultra tier
            // when estimating Pro, because remote Ultra teammates tick -1~2% even while local uses Pro.
            let mut other_significant_drop = false;
            for other_tier in ["pro", "ultra", "free", "unknown"] {
                if other_tier == tier_name {
                    continue;
                }
                let od5 = tier_bucket_5h
                    .get(&(other_tier.to_string(), bk))
                    .copied()
                    .unwrap_or(0);
                let odw = tier_bucket_wk
                    .get(&(other_tier.to_string(), bk))
                    .copied()
                    .unwrap_or(0);
                if tier_name == "pro" && other_tier == "ultra" {
                    // Only treat Ultra as active locally in this hour if Ultra dropped > 3% 5h
                    // or if Pro's own 5h drop was tiny (< 4%).
                    if od5 > 3 || (od5 > 0 && d5 < 4) {
                        other_significant_drop = true;
                        break;
                    }
                } else if tier_name == "ultra" && other_tier == "pro" {
                    // Ignore minor 1~2% Pro 99<->100 rounding ticks while Ultra is actively used.
                    if od5 > 2 || odw > 1 {
                        other_significant_drop = true;
                        break;
                    }
                } else if od5 > 0 || odw > 0 {
                    other_significant_drop = true;
                    break;
                }
            }
            if other_significant_drop {
                continue;
            }

            clean_spend += sp;
            clean_d5 += d5;
            clean_dw += dw;
            if d5 >= 3 && sp >= 2.0 {
                pure_5h_rates.push((sp / d5 as f64 * 100.0, sp, d5));
            }
            if dw >= 2 && sp >= 2.0 {
                pure_wk_rates.push((sp / dw as f64 * 100.0, sp, dw));
            }
        }

        // If attribution spans exist and cover this tier, prefer attributed spend directly!
        let mut attr_spend = 0.0f64;
        let mut attr_turns = 0u64;
        if let Some(sp_map) = spans {
            if !sp_map.is_empty() {
                let tier_id_set: HashSet<&str> = tier_accounts
                    .iter()
                    .map(|a| a.account_id.as_str())
                    .collect();
                let mut src_cache: HashMap<
                    &std::path::Path,
                    Option<&[account_usage_attribution::Span]>,
                > = HashMap::new();
                for item in recent_turns {
                    let g = item.group;
                    let Some(to) = g.max_ts_ms else {
                        continue;
                    };
                    if !is_gemini_pool_model(&g.model_id) {
                        continue;
                    }
                    let root_spans = src_cache.entry(item.root_dir).or_insert_with(|| {
                        account_usage_attribution::source_key(PLATFORM, item.root_dir)
                            .and_then(|k| sp_map.get(&k).map(Vec::as_slice))
                    });
                    let Some(root_spans) = root_spans else {
                        continue;
                    };
                    let from = if g.exact_turn_count + g.estimated_turn_count > 1 {
                        to.div_euclid(60_000) * 60_000
                    } else {
                        to
                    };
                    if let Some(owner) = account_usage_attribution::owner_at(root_spans, from, to) {
                        if tier_id_set.contains(owner) {
                            attr_spend +=
                                estimate_exact_cost_usd_at(&g.model_id, &g.exact, Some(to)).0;
                            attr_turns += g.exact_turn_count as u64;
                        }
                    }
                }
            }
        }

        // Decide best 100% 5h and 100% weekly USD for this tier.
        let (mut est_5h, mut est_wk, sample_spend, sample_wk_drop, sample_h5_drop) =
            if is_shared_pool_detected {
                // Carpool/shared account: teammates add extra quota drop in shared hours, so
                // `local_spend / total_drop` is a strict lower bound. The upper envelope (P90
                // of high-spend hours with >=5% monotonic 5h drop, falling back to >=3%)
                // isolates solo local bursts and converges to the true 100% pool capacity.
                pure_5h_rates
                    .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                let hi_strong: Vec<(f64, f64, i64)> = pure_5h_rates
                    .iter()
                    .copied()
                    .filter(|(_, sp, d5)| *sp >= 12.0 && *d5 >= 5)
                    .collect();
                let hi_5h: Vec<(f64, f64, i64)> = pure_5h_rates
                    .iter()
                    .copied()
                    .filter(|(_, sp, d5)| *sp >= 6.0 && *d5 >= 3)
                    .collect();
                let source_5h = if hi_strong.len() >= 6 {
                    &hi_strong
                } else if hi_5h.len() >= 4 {
                    &hi_5h
                } else {
                    &pure_5h_rates
                };
                let q90_5h = if !source_5h.is_empty() {
                    let idx = ((source_5h.len() as f64) * 0.90).floor() as usize;
                    let idx = idx.min(source_5h.len() - 1);
                    Some(round_usd_2(source_5h[idx].0))
                } else if clean_d5 > 0 {
                    Some(round_usd_2(clean_spend / clean_d5 as f64 * 100.0))
                } else {
                    None
                };

                let q90_wk = q90_5h
                    .map(|v5| round_usd_2(v5 * effective_ratio))
                    .or_else(|| {
                        pure_wk_rates.sort_by(|a, b| {
                            a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)
                        });
                        if !pure_wk_rates.is_empty() {
                            let idx = ((pure_wk_rates.len() as f64) * 0.90).floor() as usize;
                            let idx = idx.min(pure_wk_rates.len() - 1);
                            Some(round_usd_2(pure_wk_rates[idx].0))
                        } else if clean_dw > 0 {
                            Some(round_usd_2(clean_spend / clean_dw as f64 * 100.0))
                        } else {
                            None
                        }
                    });

                (q90_5h, q90_wk, clean_spend, clean_dw, clean_d5)
            } else if attr_turns >= 20 && (clean_wk >= 10 || clean_5h >= 15) {
                let wk =
                    (clean_wk >= 10).then(|| round_usd_2(attr_spend / clean_wk as f64 * 100.0));
                let h5 =
                    (clean_5h >= 10).then(|| round_usd_2(attr_spend / clean_5h as f64 * 100.0));
                let wk = wk.or_else(|| h5.map(|v| round_usd_2(v * effective_ratio)));
                let h5 = h5.or_else(|| wk.map(|v| round_usd_2(v / effective_ratio)));
                (h5, wk, attr_spend, clean_wk, clean_5h)
            } else {
                let h5 = (clean_d5 > 0).then(|| round_usd_2(clean_spend / clean_d5 as f64 * 100.0));
                let wk = if clean_dw >= 10 {
                    Some(round_usd_2(clean_spend / clean_dw as f64 * 100.0))
                } else {
                    h5.map(|v| round_usd_2(v * effective_ratio)).or_else(|| {
                        (clean_dw > 0).then(|| round_usd_2(clean_spend / clean_dw as f64 * 100.0))
                    })
                };
                let h5 = h5.or_else(|| wk.map(|v| round_usd_2(v / effective_ratio)));
                (h5, wk, clean_spend, clean_dw, clean_d5)
            };

        // Fallback when 14d bucketed drops were sparse (e.g. single synthetic or sparse test data):
        // if no other tier dropped at all across the entire dataset, use total spend / total drop.
        if est_wk.is_none() && est_5h.is_none() {
            let other_tier_dropped = all_accounts.iter().any(|a| {
                if a.tier == tier_name {
                    return false;
                }
                obs_by_acc.get(&a.account_id).is_some_and(|s| {
                    calc_series_drop(&s.weekly, WEEKLY_BUCKET_SEC, 2, true) > 0
                        || calc_series_drop(&s.h5, H5_BUCKET_SEC, 2, true) > 0
                })
            });
            if !other_tier_dropped {
                let tot_wk_all: i64 = tier_accounts
                    .iter()
                    .filter_map(|a| obs_by_acc.get(&a.account_id))
                    .map(|s| calc_series_drop(&s.weekly, WEEKLY_BUCKET_SEC, 2, true))
                    .sum();
                let tot_5h_all: i64 = tier_accounts
                    .iter()
                    .filter_map(|a| obs_by_acc.get(&a.account_id))
                    .map(|s| calc_series_drop(&s.h5, H5_BUCKET_SEC, 2, true))
                    .sum();
                let tot_spend: f64 = sorted_turns
                    .iter()
                    .filter(|it| is_gemini_pool_model(&it.group.model_id))
                    .map(|it| {
                        estimate_exact_cost_usd_at(
                            &it.group.model_id,
                            &it.group.exact,
                            it.group.max_ts_ms,
                        )
                        .0
                    })
                    .sum();
                if tot_spend > 0.0 && (tot_wk_all > 0 || tot_5h_all > 0) {
                    est_wk = (tot_wk_all > 0)
                        .then(|| round_usd_2(tot_spend / tot_wk_all as f64 * 100.0));
                    est_5h = (tot_5h_all > 0)
                        .then(|| round_usd_2(tot_spend / tot_5h_all as f64 * 100.0));
                    if est_wk.is_none() {
                        est_wk = est_5h.map(|v| round_usd_2(v * effective_ratio));
                    }
                    if est_5h.is_none() {
                        est_5h = est_wk.map(|v| round_usd_2(v / effective_ratio));
                    }
                }
            }
        }

        tier_capacity_map.insert(tier_name.to_string(), (est_wk, est_5h));

        let rem_weekly_factor: f64 = tier_accounts
            .iter()
            .filter_map(|acc| acc.weekly_remaining)
            .map(|rem| f64::from(rem.clamp(0, 100)) / 100.0)
            .sum();
        let rem_5h_factor: f64 = tier_accounts
            .iter()
            .filter_map(|acc| acc.h5_remaining)
            .map(|rem| f64::from(rem.clamp(0, 100)) / 100.0)
            .sum();
        let has_wk_rem = tier_accounts.iter().any(|a| a.weekly_remaining.is_some());
        let has_5h_rem = tier_accounts.iter().any(|a| a.h5_remaining.is_some());

        let model_capacities: Vec<QuotaModelCapacity> = [
            ("gemini-4-neon", "Gemini 4 Neon"),
            ("gemini-4-hydrogen", "Gemini 4 Hydrogen"),
            ("gemini-4-helium", "Gemini Helium"),
            ("gemini-4-carbon", "Gemini 4 Carbon"),
        ]
        .into_iter()
        .map(|(model_id, display_name)| {
            let rate = resolve_model_pricing_at(model_id, Some(now_ms));
            let blended = w_in * rate.input_usd_per_million
                + w_out * rate.output_usd_per_million
                + w_cr * rate.cache_read_usd_per_million
                + w_cw * rate.cache_write_usd_per_million;
            let weekly_tokens = est_wk
                .filter(|_| blended > 0.0)
                .map(|usd| (usd / blended) * 1_000_000.0);
            let h5_tokens = est_5h
                .filter(|_| blended > 0.0)
                .map(|usd| (usd / blended) * 1_000_000.0);
            let estimated_remaining_weekly_tokens = if has_wk_rem {
                weekly_tokens.map(|tok| tok * rem_weekly_factor)
            } else {
                None
            };
            let estimated_remaining_h5_tokens = if has_5h_rem {
                h5_tokens.map(|tok| tok * rem_5h_factor)
            } else {
                None
            };
            QuotaModelCapacity {
                model_id: model_id.to_string(),
                display_name: display_name.to_string(),
                blended_usd_per_million: round_usd_4(blended),
                weekly_tokens,
                h5_tokens,
                estimated_remaining_weekly_tokens,
                estimated_remaining_h5_tokens,
            }
        })
        .collect();

        let neon = model_capacities
            .iter()
            .find(|m| m.model_id == "gemini-4-neon");
        let confidence = if est_wk.is_none() && est_5h.is_none() {
            "low"
        } else if sample_wk_drop >= 40 || sample_h5_drop >= 100 {
            "high"
        } else if sample_wk_drop >= 10 || sample_h5_drop >= 30 {
            "medium"
        } else {
            "low"
        }
        .to_string();

        tier_estimates.push(SmartTierEstimate {
            tier: tier_name.to_string(),
            account_count: tier_accounts.len(),
            weekly_usd: est_wk,
            h5_usd: est_5h,
            ratio_5h_to_weekly,
            neon_weekly_tokens: neon.and_then(|n| n.weekly_tokens),
            neon_h5_tokens: neon.and_then(|n| n.h5_tokens),
            neon_remaining_weekly_tokens: neon.and_then(|n| n.estimated_remaining_weekly_tokens),
            neon_blended_usd_per_million: neon.map_or(0.0, |n| n.blended_usd_per_million),
            model_capacities,
            cache_hit_pct: global_cache_hit_pct,
            mix_is_observed,
            sample_spend_usd: round_usd_2(sample_spend),
            sample_weekly_drop: sample_wk_drop,
            sample_h5_drop: sample_h5_drop,
            sample_window_days,
            sample_window_start_ms: lookback_start_ms,
            sample_window_end_ms: lookback_end_ms,
            confidence,
            is_shared_pool_detected,
            remote_drop_ratio: round_ratio_2(remote_drop_ratio * 100.0) / 100.0,
        });
    }

    // 5. Build per-account active sessions from 5h drops (and weekly drops for free accounts)
    //    to attribute local turns to each account cleanly, even on macOS without live spans!
    let mut sessions_by_acc: HashMap<String, Vec<DropSession>> = HashMap::new();
    let mut raw_by_acc: HashMap<String, Vec<(i64, i64, i64, i32, i32)>> = HashMap::new();
    for st in &steps_5h {
        raw_by_acc.entry(st.account_id.clone()).or_default().push((
            st.start_ms,
            st.end_ms,
            st.delta,
            st.start_rem,
            st.end_rem,
        ));
    }
    for st in &steps_wk {
        if !raw_by_acc.contains_key(&st.account_id) {
            raw_by_acc.entry(st.account_id.clone()).or_default().push((
                st.start_ms,
                st.end_ms,
                st.delta,
                st.start_rem,
                st.end_rem,
            ));
        }
    }
    for (aid, ivs) in raw_by_acc {
        sessions_by_acc.insert(aid, merge_drop_sessions(ivs, SESSION_MERGE_GAP_MS));
    }

    // Determine each account's current weekly window start and current 5h window start.
    let mut acc_windows: HashMap<String, (i64, i64)> = HashMap::new();
    for acc in all_accounts {
        let obs = obs_by_acc.get(&acc.account_id);
        let h5_start = acc
            .h5_reset_at
            .map(|rst| rst.saturating_sub(5 * 3_600_000))
            .or_else(|| {
                let s = obs?;
                let last = s.h5.last()?;
                let rst = last.2?;
                s.h5.iter()
                    .find(|p| {
                        p.2.is_some_and(|r| (r - rst).abs() <= H5_BUCKET_SEC * 1_000)
                    })
                    .map(|p| p.0)
            })
            .unwrap_or(now_ms.saturating_sub(5 * 3_600_000));
        let wk_start = resolve_effective_weekly_start_ms(acc, obs, h5_start, last_7d_start_ms);
        acc_windows.insert(acc.account_id.clone(), (wk_start, h5_start));
    }

    let gap = startup_gap(active_account_hint, obs_by_acc, now_ms);

    #[derive(Default)]
    struct AccLocalUsage {
        cur_wk_spend: f64,
        cur_wk_tokens: u64,
        cur_h5_spend: f64,
        cur_h5_tokens: u64,
        d7_spend: f64,
        d7_tokens: u64,
        d7_turns: u64,
        win_spend: f64,
        win_tokens: u64,
        win_turns: u64,
    }
    let mut local_by_acc: HashMap<String, AccLocalUsage> = HashMap::new();
    let mut src_cache: HashMap<&std::path::Path, Option<&[account_usage_attribution::Span]>> =
        HashMap::new();

    for item in recent_turns {
        let g = item.group;
        let Some(to) = g.max_ts_ms else {
            continue;
        };
        if !is_gemini_pool_model(&g.model_id) {
            continue;
        }
        // First try live attribution spans (exact ownership).
        let mut owner: Option<String> = None;
        if let Some(sp_map) = spans {
            if !sp_map.is_empty() {
                let root_spans = src_cache.entry(item.root_dir).or_insert_with(|| {
                    account_usage_attribution::source_key(PLATFORM, item.root_dir)
                        .and_then(|k| sp_map.get(&k).map(Vec::as_slice))
                });
                if let Some(root_spans) = root_spans {
                    let from = if g.exact_turn_count + g.estimated_turn_count > 1 {
                        to.div_euclid(60_000) * 60_000
                    } else {
                        to
                    };
                    if let Some(id) = account_usage_attribution::owner_at(root_spans, from, to) {
                        owner = Some(id.to_string());
                    }
                }
            }
        }
        // Fallback: infer owner from quota-drop active sessions (filtering ceiling jitter
        // and recovering unpolled active-5h startup gaps).
        if owner.is_none() {
            if let Some(aid) = resolve_fallback_turn_owner(
                to,
                &sessions_by_acc,
                active_account_hint,
                gap.as_ref(),
            ) {
                owner = Some(aid.to_string());
            }
        }

        let Some(owner_id) = owner else {
            continue;
        };
        let (cost, _) = estimate_exact_cost_usd_at(&g.model_id, &g.exact, Some(to));
        let toks = g.exact.total_tokens;
        let entry = local_by_acc.entry(owner_id.clone()).or_default();
        if let Some(&(wk_start, h5_start)) = acc_windows.get(&owner_id) {
            if to >= wk_start {
                entry.cur_wk_spend += cost;
                entry.cur_wk_tokens = entry.cur_wk_tokens.saturating_add(toks);
            }
            if to >= h5_start {
                entry.cur_h5_spend += cost;
                entry.cur_h5_tokens = entry.cur_h5_tokens.saturating_add(toks);
            }
        }
        if to >= last_7d_start_ms {
            entry.d7_spend += cost;
            entry.d7_tokens = entry.d7_tokens.saturating_add(toks);
            entry.d7_turns += g.exact_turn_count as u64;
        }
        entry.win_spend += cost;
        entry.win_tokens = entry.win_tokens.saturating_add(toks);
        entry.win_turns += g.exact_turn_count as u64;
    }

    let mut account_breakdowns: Vec<SmartAccountUsageBreakdown> = all_accounts
        .iter()
        .map(|acc| {
            let usage = local_by_acc.get(&acc.account_id);
            let is_carpool = acc_is_carpool
                .get(&acc.account_id)
                .copied()
                .unwrap_or(false);
            let remote_ratio = acc_remote_ratio
                .get(&acc.account_id)
                .copied()
                .unwrap_or(0.0);
            let (tier_wk_usd, tier_5h_usd) = tier_capacity_map
                .get(&acc.tier)
                .copied()
                .unwrap_or((None, None));

            let cur_wk_total_used = acc.weekly_remaining.map(|r| (100 - r).clamp(0, 100));
            let cur_5h_total_used = acc.h5_remaining.map(|r| (100 - r).clamp(0, 100));

            let cur_wk_spend = usage.map_or(0.0, |u| u.cur_wk_spend);
            let cur_5h_spend = usage.map_or(0.0, |u| u.cur_h5_spend);

            let cur_wk_local_pct = tier_wk_usd.filter(|&cap| cap > 0.0).map(|cap| {
                let raw = (cur_wk_spend / cap) * 100.0;
                let capped = cur_wk_total_used.map_or(raw, |tot| raw.min(f64::from(tot)));
                round_ratio_2(capped.max(0.0))
            });
            let cur_5h_local_pct = tier_5h_usd.filter(|&cap| cap > 0.0).map(|cap| {
                let raw = (cur_5h_spend / cap) * 100.0;
                let capped = cur_5h_total_used.map_or(raw, |tot| raw.min(f64::from(tot)));
                round_ratio_2(capped.max(0.0))
            });

            SmartAccountUsageBreakdown {
                account_id: acc.account_id.clone(),
                email: acc.email.clone(),
                tier: acc.tier.clone(),
                subscription_tier: acc.subscription_tier.clone(),
                weekly_remaining: acc.weekly_remaining,
                weekly_reset_at: acc.weekly_reset_at,
                h5_remaining: acc.h5_remaining,
                h5_reset_at: acc.h5_reset_at,
                is_shared_carpool: is_carpool,
                remote_drop_ratio: remote_ratio,
                current_weekly_total_used_pct: cur_wk_total_used,
                current_weekly_local_used_pct: cur_wk_local_pct,
                current_weekly_local_spend_usd: round_usd_2(cur_wk_spend),
                current_weekly_local_tokens: usage.map_or(0, |u| u.cur_wk_tokens),
                current_h5_total_used_pct: cur_5h_total_used,
                current_h5_local_used_pct: cur_5h_local_pct,
                current_h5_local_spend_usd: round_usd_2(cur_5h_spend),
                current_h5_local_tokens: usage.map_or(0, |u| u.cur_h5_tokens),
                last_7d_local_spend_usd: round_usd_2(usage.map_or(0.0, |u| u.d7_spend)),
                last_7d_local_tokens: usage.map_or(0, |u| u.d7_tokens),
                last_7d_turns: usage.map_or(0, |u| u.d7_turns),
                window_local_spend_usd: round_usd_2(usage.map_or(0.0, |u| u.win_spend)),
                window_local_tokens: usage.map_or(0, |u| u.win_tokens),
                window_turns: usage.map_or(0, |u| u.win_turns),
            }
        })
        .collect();

    account_breakdowns.sort_by(|a, b| {
        let tier_rank = |t: &str| match t {
            "ultra" => 0,
            "pro" => 1,
            "free" => 2,
            _ => 3,
        };
        tier_rank(&a.tier)
            .cmp(&tier_rank(&b.tier))
            .then_with(|| {
                b.window_local_spend_usd
                    .partial_cmp(&a.window_local_spend_usd)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.email.cmp(&b.email))
    });

    (tier_estimates, account_breakdowns)
}

/// Builds merged active drop-session intervals and active-account fallback metadata from
/// `platform-quota-history-v1.sqlite` so Session Usage filters conversations/turns by account
/// consistently with Quota Calibration even before live attribution spans cover historical days.
pub(crate) fn load_account_fallback_attribution(now_ms: i64) -> AccountFallbackAttribution {
    const LOOKBACK_MS: i64 = 90 * 86_400_000;
    const MAX_STEP_GAP_MS: i64 = 3_600_000;
    const SESSION_MERGE_GAP_MS: i64 = 15 * 60_000;

    let raw_accounts = account::list_accounts().unwrap_or_default();
    let metas: Vec<CalibrationAccountMeta> = raw_accounts
        .into_iter()
        .map(|acc| CalibrationAccountMeta {
            account_id: acc.id,
            email: acc.email,
            created_at: acc.created_at,
            tier_hint: acc.quota.as_ref().and_then(|q| {
                normalize_tier_hint(q.subscription_tier.as_deref(), q.tier_id.as_deref())
            }),
            subscription_tier: None,
        })
        .collect();
    let Ok((_, obs_by_acc)) =
        load_quota_observations(&metas, now_ms, Some(now_ms.saturating_sub(LOOKBACK_MS)))
    else {
        return AccountFallbackAttribution::default();
    };

    let active_hint = load_active_account_hint(&metas);
    let mut sessions_by_acc: HashMap<String, Vec<DropSession>> = HashMap::new();

    for meta in &metas {
        let Some(series) = obs_by_acc.get(&meta.account_id) else {
            continue;
        };
        let mut raw: Vec<(i64, i64, i64, i32, i32)> = Vec::new();
        let src = if !series.h5.is_empty() {
            (&series.h5, H5_BUCKET_SEC)
        } else {
            (&series.weekly, WEEKLY_BUCKET_SEC)
        };
        let cleaned = clean_spike_points(src.0);
        for pair in cleaned.windows(2) {
            let (a_ts, a_rem, a_rst) = pair[0];
            let (b_ts, b_rem, b_rst) = pair[1];
            let same_bucket = match (a_rst, b_rst) {
                (Some(r0), Some(r1)) => (r1 - r0).abs() <= src.1 * 1_000,
                _ => true,
            };
            if same_bucket && b_rem < a_rem && b_ts >= a_ts && (b_ts - a_ts) <= MAX_STEP_GAP_MS {
                raw.push((a_ts, b_ts, i64::from(a_rem - b_rem), a_rem, b_rem));
            }
        }
        // Also capture 3p-weekly drops for Claude sessions
        let cleaned_3p = clean_spike_points(&series.third_party);
        for pair in cleaned_3p.windows(2) {
            let (a_ts, a_rem, a_rst) = pair[0];
            let (b_ts, b_rem, b_rst) = pair[1];
            let same_bucket = match (a_rst, b_rst) {
                (Some(r0), Some(r1)) => (r1 - r0).abs() <= WEEKLY_BUCKET_SEC * 1_000,
                _ => true,
            };
            if same_bucket && b_rem < a_rem && b_ts >= a_ts && (b_ts - a_ts) <= MAX_STEP_GAP_MS {
                raw.push((a_ts, b_ts, i64::from(a_rem - b_rem), a_rem, b_rem));
            }
        }
        if raw.is_empty() {
            continue;
        }
        sessions_by_acc.insert(
            meta.account_id.clone(),
            merge_drop_sessions(raw, SESSION_MERGE_GAP_MS),
        );
    }

    AccountFallbackAttribution {
        sessions_by_acc,
        startup_gap: startup_gap(active_hint.as_ref(), &obs_by_acc, now_ms),
        active_hint,
    }
}

#[cfg(test)]
fn compute_quota_calibration(
    accounts_meta: &[CalibrationAccountMeta],
    obs_by_acc: &HashMap<String, AccountObservationSeries>,
    turns: &[CalibrationTurnItem<'_>],
    spans: Option<&account_usage_attribution::Spans>,
    request: &QuotaCalibrationRequest,
    now_ms: i64,
    has_quota_history: bool,
) -> QuotaCalibrationResponse {
    compute_quota_calibration_with_hint(
        accounts_meta,
        obs_by_acc,
        turns,
        spans,
        None,
        request,
        now_ms,
        has_quota_history,
    )
}

fn compute_quota_calibration_with_hint(
    accounts_meta: &[CalibrationAccountMeta],
    obs_by_acc: &HashMap<String, AccountObservationSeries>,
    turns: &[CalibrationTurnItem<'_>],
    spans: Option<&account_usage_attribution::Spans>,
    active_account_hint: Option<&ActiveAccountHint>,
    request: &QuotaCalibrationRequest,
    now_ms: i64,
    has_quota_history: bool,
) -> QuotaCalibrationResponse {
    let mut all_accounts: Vec<CalibrationAccountInfo> = accounts_meta
        .iter()
        .map(|meta| {
            let obs = obs_by_acc.get(&meta.account_id);
            let tier = classify_account_tier(meta);
            let w_last = obs.and_then(|s| s.weekly.last());
            let h5_last = obs.and_then(|s| s.h5.last());
            let p3_last = obs.and_then(|s| s.third_party.last());
            let latest_observed_at = [w_last, h5_last, p3_last]
                .into_iter()
                .flatten()
                .map(|pt| pt.0)
                .max()
                .unwrap_or(0);
            CalibrationAccountInfo {
                account_id: meta.account_id.clone(),
                email: meta.email.clone(),
                tier,
                subscription_tier: meta.subscription_tier.clone(),
                weekly_remaining: w_last.map(|p| p.1),
                weekly_reset_at: w_last.and_then(|p| p.2),
                h5_remaining: h5_last.map(|p| p.1),
                h5_reset_at: h5_last.and_then(|p| p.2),
                third_party_remaining: p3_last.map(|p| p.1),
                third_party_reset_at: p3_last.and_then(|p| p.2),
                latest_observed_at,
            }
        })
        .collect();

    let tier_order = ["ultra", "pro", "free", "unknown"];
    let mut tier_set: HashSet<&str> = HashSet::new();
    for acc in &all_accounts {
        tier_set.insert(acc.tier.as_str());
    }
    let available_tiers: Vec<String> = tier_order
        .iter()
        .filter(|t| tier_set.contains(**t))
        .map(|t| (*t).to_string())
        .collect();

    let selected_account_id = request
        .account_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let resolved_tier = if let Some(ref aid) = selected_account_id {
        if all_accounts.iter().any(|a| &a.account_id == aid) {
            "account".to_string()
        } else {
            "all".to_string()
        }
    } else {
        match request
            .tier
            .as_deref()
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("all") => "all".to_string(),
            Some("ultra") => "ultra".to_string(),
            Some("pro") => "pro".to_string(),
            Some("free") => "free".to_string(),
            Some("unknown") => "unknown".to_string(),
            _ => {
                // "auto" or unspecified: pick tier with highest observed weekly quota drop
                let mut best_tier: Option<String> = None;
                let mut best_score = (-1i64, -1i32);
                for (priority_idx, tier_name) in
                    ["pro", "ultra", "free", "unknown"].iter().enumerate()
                {
                    if !tier_set.contains(*tier_name) {
                        continue;
                    }
                    let tier_drop: i64 = all_accounts
                        .iter()
                        .filter(|a| a.tier == *tier_name)
                        .filter_map(|a| obs_by_acc.get(&a.account_id))
                        .map(|s| calc_series_drop(&s.weekly, WEEKLY_BUCKET_SEC, 4, false))
                        .sum();
                    let tier_priority = -(priority_idx as i32);
                    let score = (tier_drop, tier_priority);
                    if score > best_score {
                        best_score = score;
                        best_tier = Some((*tier_name).to_string());
                    }
                }
                best_tier.unwrap_or_else(|| "all".to_string())
            }
        }
    };

    let scoped_accounts: Vec<CalibrationAccountInfo> = if let Some(ref aid) = selected_account_id {
        all_accounts
            .iter()
            .filter(|a| &a.account_id == aid)
            .cloned()
            .collect()
    } else if resolved_tier == "all" {
        all_accounts.clone()
    } else {
        all_accounts
            .iter()
            .filter(|a| a.tier == resolved_tier)
            .cloned()
            .collect()
    };

    let scoped_set: HashSet<String> = scoped_accounts
        .iter()
        .map(|a| a.account_id.clone())
        .collect();
    let scoped_ids: Vec<String> = scoped_accounts
        .iter()
        .map(|a| a.account_id.clone())
        .collect();

    let min_reset_accounts = if scoped_ids.len() >= 2 { 2 } else { 1 };
    let reset_events_internal = detect_reset_events(&scoped_ids, obs_by_acc, min_reset_accounts);
    let era_specs = build_eras(&scoped_ids, obs_by_acc, &reset_events_internal, now_ms);

    let mut sorted_turns: Vec<&CalibrationTurnItem<'_>> = turns
        .iter()
        .filter(|item| item.group.exact_turn_count > 0 && item.group.max_ts_ms.is_some())
        .collect();
    sorted_turns.sort_by_key(|item| item.group.max_ts_ms.unwrap_or(0));

    let mut any_window_attributed = false;
    let eras: Vec<QuotaCalibrationEra> = era_specs
        .iter()
        .map(|spec| {
            let window_turns = slice_window_turns(&sorted_turns, spec.start_ms, spec.end_ms);
            let use_attr = spans.is_some_and(|sp| should_use_attributed_turns(sp, window_turns));
            if spec.is_current && use_attr {
                any_window_attributed = true;
            }
            analyze_window(
                spec.id.clone(),
                spec.index,
                spec.is_current,
                spec.start_ms,
                spec.end_ms,
                now_ms,
                &all_accounts,
                &scoped_accounts,
                obs_by_acc,
                window_turns,
                if use_attr { spans } else { None },
            )
        })
        .collect();

    let custom_window = if request.since_ms.is_some() || request.until_ms.is_some() {
        let t0 = request
            .since_ms
            .unwrap_or_else(|| era_specs.last().map_or(0, |e| e.start_ms));
        let t1 = request
            .until_ms
            .unwrap_or_else(|| now_ms.saturating_add(60_000))
            .max(t0.saturating_add(1));
        let window_turns = slice_window_turns(&sorted_turns, t0, t1);
        let use_attr = spans.is_some_and(|sp| should_use_attributed_turns(sp, window_turns));
        if use_attr {
            any_window_attributed = true;
        }
        Some(analyze_window(
            "custom".to_string(),
            0,
            true,
            t0,
            t1,
            now_ms,
            &all_accounts,
            &scoped_accounts,
            obs_by_acc,
            window_turns,
            if use_attr { spans } else { None },
        ))
    } else {
        None
    };

    let attribution_mode = if any_window_attributed {
        "attributed".to_string()
    } else {
        "local_pool".to_string()
    };

    let (tier_estimates, account_breakdowns) = compute_tier_smart_estimates_and_breakdowns(
        &all_accounts,
        obs_by_acc,
        &sorted_turns,
        spans,
        active_account_hint,
        request.since_ms,
        request.until_ms,
        now_ms,
    );

    all_accounts.sort_by(|a, b| {
        let a_in = scoped_set.contains(&a.account_id);
        let b_in = scoped_set.contains(&b.account_id);
        b_in.cmp(&a_in)
            .then_with(|| b.latest_observed_at.cmp(&a.latest_observed_at))
            .then_with(|| a.email.cmp(&b.email))
    });

    let accounts = all_accounts
        .into_iter()
        .map(|acc| {
            let in_scope = scoped_set.contains(&acc.account_id);
            QuotaCalibrationAccountSummary {
                account_id: acc.account_id,
                email: acc.email,
                tier: acc.tier,
                subscription_tier: acc.subscription_tier,
                in_scope,
                weekly_remaining: acc.weekly_remaining,
                weekly_reset_at: acc.weekly_reset_at,
                h5_remaining: acc.h5_remaining,
                h5_reset_at: acc.h5_reset_at,
                third_party_remaining: acc.third_party_remaining,
                third_party_reset_at: acc.third_party_reset_at,
                latest_observed_at: acc.latest_observed_at,
            }
        })
        .collect();

    let reset_events = reset_events_internal
        .into_iter()
        .map(|ev| QuotaResetEvent {
            event_start_ms: ev.event_start_ms,
            event_end_ms: ev.event_end_ms,
            account_count: ev.account_count,
        })
        .collect();

    QuotaCalibrationResponse {
        generated_at_ms: now_ms,
        has_quota_history,
        resolved_tier,
        selected_account_id,
        attribution_mode,
        available_tiers,
        accounts,
        reset_events,
        eras,
        custom_window,
        tier_estimates,
        account_breakdowns,
    }
}

fn load_quota_observations(
    accounts_meta: &[CalibrationAccountMeta],
    now_ms: i64,
    request_since_ms: Option<i64>,
) -> Result<(bool, HashMap<String, AccountObservationSeries>), String> {
    let path = platform_quota_history::history_path()?;
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok((false, HashMap::new()));
    }
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Failed to open quota history database: {e}"))?;
    conn.busy_timeout(Duration::from_millis(500))
        .map_err(|e| e.to_string())?;

    let initialized: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='quota_observations')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !initialized {
        return Ok((false, HashMap::new()));
    }

    let default_floor = now_ms.saturating_sub(MAX_CALIBRATION_LOOKBACK_MS);
    let min_observed_at = request_since_ms
        .map(|since| since.min(default_floor))
        .unwrap_or(default_floor);

    let mut obs_by_acc: HashMap<String, AccountObservationSeries> = HashMap::new();
    let mut has_any_rows = false;

    // Strictly match `(platform, account_id, account_created_at)` to preserve account-generation
    // isolation, and bound per-account rows so large historical databases never cause unbounded
    // memory allocation or lock retention.
    let mut stmt = conn
        .prepare(
            "SELECT metric, observed_at, remaining, reset_at
             FROM quota_observations
             WHERE platform = ?1
               AND account_id = ?2
               AND account_created_at = ?3
               AND metric IN ('gemini-weekly', 'gemini-5h', '3p-weekly')
               AND observed_at >= ?4
             ORDER BY observed_at DESC
             LIMIT ?5",
        )
        .map_err(|e| e.to_string())?;

    for meta in accounts_meta {
        let mut collected = AccountObservationSeries::default();
        let mut count = 0usize;
        let mut rows = stmt
            .query(rusqlite::params![
                PLATFORM,
                meta.account_id,
                meta.created_at,
                min_observed_at,
                MAX_OBSERVATIONS_PER_ACCOUNT
            ])
            .map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            count += 1;
            let metric: String = row.get(0).map_err(|e| e.to_string())?;
            let observed_at: i64 = row.get(1).map_err(|e| e.to_string())?;
            let remaining: i32 = row.get(2).map_err(|e| e.to_string())?;
            let reset_at: Option<i64> = row.get(3).map_err(|e| e.to_string())?;
            match metric.as_str() {
                "gemini-weekly" => collected.weekly.push((observed_at, remaining, reset_at)),
                "gemini-5h" => collected.h5.push((observed_at, remaining, reset_at)),
                "3p-weekly" => collected
                    .third_party
                    .push((observed_at, remaining, reset_at)),
                _ => {}
            }
        }

        if count > 0 {
            collected.weekly.reverse();
            collected.h5.reverse();
            collected.third_party.reverse();
            has_any_rows = true;
            obs_by_acc.insert(meta.account_id.clone(), collected);
        }
    }

    Ok((has_any_rows, obs_by_acc))
}

fn collect_turn_items(scan: &ScanResult) -> Vec<CalibrationTurnItem<'_>> {
    let mut items = Vec::new();
    for conv in &scan.conversations {
        let root_dir = scan
            .companion_data_dirs
            .get(&conv.summary.conversation_id)
            .map(AsRef::as_ref)
            .unwrap_or(scan.data_dir.as_path());
        for group in &conv.turn_groups {
            items.push(CalibrationTurnItem { root_dir, group });
        }
    }
    items
}

pub fn analyze_quota_capacity(
    request: Option<QuotaCalibrationRequest>,
) -> Result<QuotaCalibrationResponse, String> {
    let request = request.unwrap_or_default();
    let now_ms = Utc::now().timestamp_millis();

    let raw_accounts = account::list_accounts().unwrap_or_default();
    let accounts_meta: Vec<CalibrationAccountMeta> = raw_accounts
        .into_iter()
        .map(|acc| {
            let subscription_tier = acc.quota.as_ref().and_then(|q| {
                q.subscription_tier
                    .as_deref()
                    .map(str::trim)
                    .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("unknown"))
                    .map(ToString::to_string)
                    .or_else(|| {
                        q.tier_id
                            .as_deref()
                            .map(str::trim)
                            .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("unknown"))
                            .map(ToString::to_string)
                    })
            });
            let tier_hint = acc.quota.as_ref().and_then(|q| {
                normalize_tier_hint(q.subscription_tier.as_deref(), q.tier_id.as_deref())
            });
            CalibrationAccountMeta {
                account_id: acc.id,
                email: acc.email,
                created_at: acc.created_at,
                tier_hint,
                subscription_tier,
            }
        })
        .collect();

    let (has_quota_history, obs_by_acc) =
        load_quota_observations(&accounts_meta, now_ms, request.since_ms)?;

    let storage_dir = resolve_storage_dir()?;
    let entry = match read_snapshot_if_matching(&storage_dir) {
        Some(hit) => hit,
        None => run_coordinated_scan(storage_dir, false, true)?,
    };
    let turn_items = collect_turn_items(&entry.scan);
    let spans = account_usage_attribution::snapshot(PLATFORM).ok();
    let active_account_hint = load_active_account_hint(&accounts_meta);

    Ok(compute_quota_calibration_with_hint(
        &accounts_meta,
        &obs_by_acc,
        &turn_items,
        spans.as_ref(),
        active_account_hint.as_ref(),
        &request,
        now_ms,
        has_quota_history,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::antigravity_token_usage::pricing::TS_DEC_1_2026_MS;
    use crate::modules::antigravity_token_usage::types::ExactTokenTotals;
    use std::path::Path;

    fn make_group(
        ts_ms: i64,
        model_id: &str,
        inp: u64,
        out: u64,
        think: u64,
        cr: u64,
    ) -> ResolvedTurnGroup {
        ResolvedTurnGroup {
            minute_slot: Some(ts_ms.div_euclid(60_000)),
            max_ts_ms: Some(ts_ms),
            model_id: model_id.to_string(),
            model_display_name: format_model_display_name(model_id),
            api_provider: "Google Gemini".to_string(),
            exact_turn_count: 1,
            estimated_turn_count: 0,
            exact: ExactTokenTotals {
                input_tokens: inp,
                output_tokens: out,
                thinking_tokens: think,
                cache_read_tokens: cr,
                cache_write_tokens: 0,
                total_tokens: inp + out + think + cr,
            },
            estimated: Default::default(),
        }
    }

    #[test]
    fn clean_spike_points_removes_interior_100_glitch_only() {
        let pts = vec![
            (1, 60, Some(1000)),
            (2, 55, Some(1000)),
            (3, 100, Some(1000)),
            (4, 52, Some(1000)),
            (5, 48, Some(1000)),
        ];
        let cleaned = clean_spike_points(&pts);
        assert_eq!(cleaned.len(), 4);
        assert!(!cleaned.iter().any(|p| p.0 == 3));

        // Real reset (remains >= 95 afterward) should be preserved
        let reset_pts = vec![
            (1, 30, Some(1000)),
            (2, 20, Some(1000)),
            (3, 100, Some(2000)),
            (4, 99, Some(2000)),
            (5, 98, Some(2000)),
        ];
        assert_eq!(clean_spike_points(&reset_pts).len(), 5);
    }

    #[test]
    fn calc_series_drop_accumulates_monotonic_floor_and_ignores_jitter() {
        let rst1 = 1_800_000_000_000i64;
        let rst2 = rst1 + 7 * 86_400_000;
        let pts = vec![
            (100, 90, Some(rst1)),
            (200, 85, Some(rst1)),
            (300, 86, Some(rst1)), // +1% rounding bounce ignored
            (400, 80, Some(rst1)), // +5% (total 10%)
            (500, 100, Some(rst2)),
            (600, 95, Some(rst2)),
            (700, 90, Some(rst2)),
            (800, 88, Some(rst2)), // +12% in bucket 2
        ];
        assert_eq!(calc_series_drop(&pts, WEEKLY_BUCKET_SEC, 4, false), 22);
    }

    #[test]
    fn detect_reset_events_requires_two_accounts_for_multi_and_one_for_single() {
        let t0 = 1_796_000_000_000i64;
        let rst1 = t0 + 5 * 86_400_000;
        let rst2 = rst1 + 7 * 86_400_000;

        let mut obs = HashMap::new();
        obs.insert(
            "a1".to_string(),
            AccountObservationSeries {
                weekly: vec![(t0, 40, Some(rst1)), (t0 + 600_000, 100, Some(rst2))],
                ..Default::default()
            },
        );
        obs.insert(
            "a2".to_string(),
            AccountObservationSeries {
                weekly: vec![(t0, 50, Some(rst1)), (t0 + 900_000, 100, Some(rst2))],
                ..Default::default()
            },
        );

        let multi_events = detect_reset_events(&["a1".into(), "a2".into()], &obs, 2);
        assert_eq!(multi_events.len(), 1);
        assert_eq!(multi_events[0].account_count, 2);

        // Single account alone wouldn't satisfy min_accounts=2, but satisfies min_accounts=1
        assert!(detect_reset_events(&["a1".into()], &obs, 2).is_empty());
        assert_eq!(detect_reset_events(&["a1".into()], &obs, 1).len(), 1);
    }

    #[test]
    fn end_to_end_calibration_computes_eras_time_aware_cost_and_capacities() {
        let pre_dec1 = TS_DEC_1_2026_MS - 10_000_000;
        let reset_ts = TS_DEC_1_2026_MS + 3_600_000;
        let post_dec1 = reset_ts + 3_600_000;

        let rst1 = pre_dec1 + 5 * 86_400_000;
        let rst2 = rst1 + 7 * 86_400_000;
        let h5_rst = post_dec1 + 5 * 3_600_000;

        let accounts_meta = vec![
            CalibrationAccountMeta {
                account_id: "pro_1".into(),
                email: "pro1@example.com".into(),
                created_at: 1,
                tier_hint: Some("pro".into()),
                subscription_tier: Some("g1-pro-tier".into()),
            },
            CalibrationAccountMeta {
                account_id: "pro_2".into(),
                email: "pro2@example.com".into(),
                created_at: 1,
                tier_hint: Some("pro".into()),
                subscription_tier: Some("g1-pro-tier".into()),
            },
            CalibrationAccountMeta {
                account_id: "free_1".into(),
                email: "free1@example.com".into(),
                created_at: 1,
                tier_hint: Some("free".into()),
                subscription_tier: Some("free-tier".into()),
            },
        ];

        let mut obs = HashMap::new();
        obs.insert(
            "pro_1".into(),
            AccountObservationSeries {
                weekly: vec![
                    (pre_dec1, 100, Some(rst1)),
                    (pre_dec1 + 1000, 90, Some(rst1)),
                    (pre_dec1 + 2000, 80, Some(rst1)),
                    (pre_dec1 + 3000, 75, Some(rst1)), // 25% drop in Era 1
                    (reset_ts, 100, Some(rst2)),
                    (post_dec1, 90, Some(rst2)),
                    (post_dec1 + 1000, 80, Some(rst2)),
                    (post_dec1 + 2000, 75, Some(rst2)), // 25% drop in Era 2
                ],
                h5: vec![
                    (post_dec1, 100, Some(h5_rst)),
                    (post_dec1 + 1000, 60, Some(h5_rst)),
                    (post_dec1 + 2000, 0, Some(h5_rst)), // 100% 5h drop in Era 2
                ],
                third_party: Vec::new(),
            },
        );
        obs.insert(
            "pro_2".into(),
            AccountObservationSeries {
                weekly: vec![
                    (pre_dec1, 100, Some(rst1)),
                    (pre_dec1 + 1000, 95, Some(rst1)),
                    (pre_dec1 + 2000, 80, Some(rst1)),
                    (pre_dec1 + 3000, 75, Some(rst1)), // 25% drop in Era 1
                    (reset_ts + 60_000, 100, Some(rst2)),
                    (post_dec1, 95, Some(rst2)),
                    (post_dec1 + 1000, 80, Some(rst2)),
                    (post_dec1 + 2000, 75, Some(rst2)), // 25% drop in Era 2
                ],
                h5: Vec::new(),
                third_party: Vec::new(),
            },
        );
        obs.insert(
            "free_1".into(),
            AccountObservationSeries {
                weekly: vec![(pre_dec1, 100, Some(rst1))],
                ..Default::default()
            },
        );

        // Era 1: 12.5M Carbon input pre-Dec 1 ($2/1M = $25) => 50% total drop => $50 weekly pool
        // Era 2: 12.5M Carbon input post-Dec 1 ($4/1M = $50) => 50% total drop => $100 weekly pool, 100% 5h drop => $50 5h pool? Wait: 5h drop=100% => $50!
        // Let's use 6.25M Carbon post-Dec 1 ($4/1M = $25) and 25% total weekly drop? Even cleaner: 12.5M Carbon ($50) with 50% weekly drop ($100) and 200% 5h drop? Or 6.25M ($25) with 100% 5h drop ($25).
        // With 12.5M ($50) and 100% 5h drop: est_5h_usd = $50, est_weekly_usd = $100.
        let g1 = make_group(pre_dec1 + 1500, "gemini-4-carbon-high", 12_500_000, 0, 0, 0);
        let g2 = make_group(
            post_dec1 + 1500,
            "gemini-4-carbon-high",
            12_500_000,
            0,
            0,
            0,
        );
        let g_claude = make_group(post_dec1 + 1600, "claude-opus-5-5-high", 1_000_000, 0, 0, 0);
        let root = Path::new("/tmp");
        let turns = vec![
            CalibrationTurnItem {
                root_dir: root,
                group: &g1,
            },
            CalibrationTurnItem {
                root_dir: root,
                group: &g2,
            },
            CalibrationTurnItem {
                root_dir: root,
                group: &g_claude,
            },
        ];

        let resp = compute_quota_calibration(
            &accounts_meta,
            &obs,
            &turns,
            None,
            &QuotaCalibrationRequest::default(),
            post_dec1 + 5_000,
            true,
        );

        assert_eq!(resp.resolved_tier, "pro");
        assert_eq!(resp.attribution_mode, "local_pool");
        assert_eq!(resp.reset_events.len(), 1);
        assert_eq!(resp.eras.len(), 2);

        let era1 = &resp.eras[0];
        assert_eq!(era1.weekly_drop, 50);
        assert_eq!(era1.gemini_cost_usd, 25.0);
        assert_eq!(era1.est_weekly_usd, Some(50.0));
        assert_eq!(era1.confidence, "high");

        let era2 = &resp.eras[1];
        assert!(era2.is_current);
        assert_eq!(era2.weekly_drop, 50);
        assert_eq!(era2.h5_drop, 100);
        assert_eq!(era2.gemini_cost_usd, 50.0);
        assert_eq!(era2.third_party_cost_usd, 4.0);
        assert_eq!(era2.est_weekly_usd, Some(100.0));
        assert_eq!(era2.est_5h_usd, Some(50.0));
        assert_eq!(era2.ratio_5h_to_weekly, Some(2.0));
        assert!(era2.mix_is_observed);
        // Hydrogen blended with 100% input = $1.50/1M => $100 / $1.50 * 1M = 66.67M
        let hydro = era2
            .model_capacities
            .iter()
            .find(|c| c.model_id == "gemini-4-hydrogen")
            .unwrap();
        assert!((hydro.weekly_tokens.unwrap() - 66_666_666.67).abs() < 100.0);
        // pro_1 (75%) + pro_2 (75%) => 1.50x remaining weekly tokens
        assert!((hydro.estimated_remaining_weekly_tokens.unwrap() - 100_000_000.0).abs() < 100.0);
        let helium = era2
            .model_capacities
            .iter()
            .find(|c| c.model_id == "gemini-4-helium")
            .unwrap();
        assert!((helium.weekly_tokens.unwrap() - 66_666_666.67).abs() < 100.0);
        assert!((helium.estimated_remaining_weekly_tokens.unwrap() - 100_000_000.0).abs() < 100.0);

        // Selecting only `pro_1` without attribution spans while `pro_2` ALSO dropped 25% in
        // Era 2 must NOT divide mixed local spend by `pro_1`'s drop alone.
        let single_unattributed = compute_quota_calibration(
            &accounts_meta,
            &obs,
            &turns,
            None,
            &QuotaCalibrationRequest {
                account_id: Some("pro_1".into()),
                ..Default::default()
            },
            post_dec1 + 5_000,
            true,
        );
        assert_eq!(
            single_unattributed.eras.last().unwrap().best_weekly_usd,
            None
        );
        assert_eq!(single_unattributed.eras.last().unwrap().confidence, "low");
    }

    #[test]
    fn current_cycle_crossing_price_transition_uses_now_pricing_for_remaining_tokens_and_never_guesses_unknown_tier(
    ) {
        let pre_dec1 = TS_DEC_1_2026_MS - 4 * 86_400_000;
        let now_post_dec1 = TS_DEC_1_2026_MS + 86_400_000; // Midpoint would still be < Dec 1!
        let rst = now_post_dec1 + 2 * 86_400_000;

        let accounts_meta = vec![CalibrationAccountMeta {
            account_id: "acc_unknown".into(),
            email: "unknown@example.com".into(),
            created_at: 1,
            tier_hint: None,
            subscription_tier: None,
        }];
        let mut obs = HashMap::new();
        obs.insert(
            "acc_unknown".into(),
            AccountObservationSeries {
                weekly: vec![
                    (pre_dec1, 100, Some(rst)),
                    (pre_dec1 + 1000, 90, Some(rst)),
                    (pre_dec1 + 2000, 80, Some(rst)),
                    (pre_dec1 + 3000, 50, Some(rst)), // 50% drop, 50% remaining
                ],
                ..Default::default()
            },
        );
        // 12.5M Carbon input pre-Dec 1 @ $2/1M = $25 spend -> 50% drop => $50 100% weekly pool
        let g1 = make_group(pre_dec1 + 1500, "gemini-4-carbon-high", 12_500_000, 0, 0, 0);
        let root = Path::new("/tmp");
        let turns = vec![CalibrationTurnItem {
            root_dir: root,
            group: &g1,
        }];

        let resp = compute_quota_calibration(
            &accounts_meta,
            &obs,
            &turns,
            None,
            &QuotaCalibrationRequest::default(),
            now_post_dec1,
            true,
        );

        assert_eq!(resp.accounts[0].tier, "unknown");
        let era = resp.eras.last().unwrap();
        assert_eq!(era.best_weekly_usd, Some(50.0));
        // Current active Carbon input pricing at `now_post_dec1` is $4/1M (NOT midpoint $2/1M!):
        // $50 / $4 * 1M = 12.5M full weekly capacity; 50% remaining = 6.25M remaining tokens.
        let carbon = era
            .model_capacities
            .iter()
            .find(|c| c.model_id == "gemini-4-carbon")
            .unwrap();
        assert!((carbon.blended_usd_per_million - 4.0).abs() < 0.001);
        assert!((carbon.weekly_tokens.unwrap() - 12_500_000.0).abs() < 100.0);
        assert!((carbon.estimated_remaining_weekly_tokens.unwrap() - 6_250_000.0).abs() < 100.0);
    }

    #[test]
    fn smart_cache_rate_distinguishes_no_sample_from_measured_zero_and_ninety() {
        let now = TS_DEC_1_2026_MS + 86_400_000;
        let account = CalibrationAccountMeta {
            account_id: "pro".into(),
            email: "pro@example.com".into(),
            created_at: 1,
            tier_hint: Some("pro".into()),
            subscription_tier: Some("g1-pro-tier".into()),
        };
        for (input, cached, expected) in [(0, 0, None), (100, 0, Some(0.0)), (10, 90, Some(90.0))] {
            let group = make_group(now - 1000, "gemini-4-neon-high", input, 20, 0, cached);
            let turn = CalibrationTurnItem {
                root_dir: Path::new("/tmp"),
                group: &group,
            };
            let response = compute_quota_calibration(
                std::slice::from_ref(&account),
                &HashMap::new(),
                &[turn],
                None,
                &QuotaCalibrationRequest::default(),
                now,
                true,
            );
            let estimate = &response.tier_estimates[0];
            assert_eq!(estimate.cache_hit_pct, expected);
            assert!(!estimate.mix_is_observed);
        }
    }

    #[test]
    fn smart_tier_estimates_separate_pro_and_shared_ultra_carpool_usage() {
        // Construct 10 hours of real-like activity:
        // - Hours 0..5: Pro account drops -10% 5h and -2.5% weekly per hour while local spends $3/h
        //   => Pro 100% 5h = $30, 100% Weekly = $120.
        //   Meanwhile Ultra drops -1% 5h remotely during Hour 1 (carpool noise, <=3% so ignored by Pro!).
        // - Hours 5..8: Ultra drops -10% 5h per hour while local spends $35/h (solo)
        //   => Ultra 100% 5h = $350, and with 5h/weekly ratio ~3.5x => ~$1225 weekly.
        // - Hours 8..10: Ultra drops -10% 5h per hour with $0 local spend (teammates using carpool!)
        //   => remote_drop_ratio >= 0.12 => is_shared_carpool = true!
        let base_ms = TS_DEC_1_2026_MS + 10 * 86_400_000;
        let now_ms = base_ms + 11 * 3_600_000;
        let wk_rst = now_ms + 5 * 86_400_000;
        let h5_rst = now_ms + 1 * 3_600_000; // active 5h window = [base + 7h, base + 12h]

        let accounts_meta = vec![
            CalibrationAccountMeta {
                account_id: "pro_1".into(),
                email: "pro1@example.com".into(),
                created_at: 1,
                tier_hint: Some("pro".into()),
                subscription_tier: Some("g1-pro-tier".into()),
            },
            CalibrationAccountMeta {
                account_id: "ultra_1".into(),
                email: "ultra1@example.com".into(),
                created_at: 1,
                tier_hint: Some("ultra".into()),
                subscription_tier: Some("g1-ultra-tier".into()),
            },
        ];

        let mut pro_5h = Vec::new();
        let mut pro_wk = Vec::new();
        let mut rem_p5 = 100;
        let mut rem_pw = 100;
        for h in 0..5 {
            let t0 = base_ms + h * 3_600_000 + 60_000;
            let t1 = t0 + 1_800_000;
            pro_5h.push((t0, rem_p5, Some(h5_rst)));
            rem_p5 -= 10;
            pro_5h.push((t1, rem_p5, Some(h5_rst)));

            pro_wk.push((t0, rem_pw, Some(wk_rst)));
            rem_pw -= 3;
            pro_wk.push((t1, rem_pw, Some(wk_rst)));
        }

        let mut ult_5h = Vec::new();
        let mut ult_wk = Vec::new();
        let mut rem_u5 = 100;
        let mut rem_uw = 100;
        // Remote 1% tick during Pro hour 1
        ult_5h.push((base_ms + 3_600_000 + 60_000, rem_u5, Some(h5_rst)));
        rem_u5 -= 1;
        ult_5h.push((base_ms + 3_600_000 + 1_200_000, rem_u5, Some(h5_rst)));
        // Solo high-spend hours 5..8 (-10% 5h, -3% wk each)
        for h in 5..8 {
            let t0 = base_ms + h * 3_600_000 + 60_000;
            let t1 = t0 + 1_800_000;
            ult_5h.push((t0, rem_u5, Some(h5_rst)));
            rem_u5 -= 10;
            ult_5h.push((t1, rem_u5, Some(h5_rst)));
            ult_wk.push((t0, rem_uw, Some(wk_rst)));
            rem_uw -= 3;
            ult_wk.push((t1, rem_uw, Some(wk_rst)));
        }
        // Remote-only hours 8..10 (-10% 5h, -3% wk each, $0 local spend)
        for h in 8..10 {
            let t0 = base_ms + h * 3_600_000 + 60_000;
            let t1 = t0 + 1_800_000;
            ult_5h.push((t0, rem_u5, Some(h5_rst)));
            rem_u5 -= 10;
            ult_5h.push((t1, rem_u5, Some(h5_rst)));
            ult_wk.push((t0, rem_uw, Some(wk_rst)));
            rem_uw -= 3;
            ult_wk.push((t1, rem_uw, Some(wk_rst)));
        }

        let mut obs = HashMap::new();
        obs.insert(
            "pro_1".into(),
            AccountObservationSeries {
                weekly: pro_wk,
                h5: pro_5h,
                third_party: Vec::new(),
            },
        );
        obs.insert(
            "ultra_1".into(),
            AccountObservationSeries {
                weekly: ult_wk,
                h5: ult_5h,
                third_party: Vec::new(),
            },
        );

        // Neon input = $3/1M => 1M input = $3.00
        let mut groups = Vec::new();
        for h in 0..5 {
            groups.push(make_group(
                base_ms + h * 3_600_000 + 900_000,
                "gemini-4-neon-high",
                1_000_000,
                0,
                0,
                0,
            ));
        }
        // Ultra solo hours: $35/h => 11.6667M Neon input
        for h in 5..8 {
            groups.push(make_group(
                base_ms + h * 3_600_000 + 900_000,
                "gemini-4-neon-high",
                11_666_667,
                0,
                0,
                0,
            ));
        }
        let root = Path::new("/tmp");
        let turns: Vec<CalibrationTurnItem<'_>> = groups
            .iter()
            .map(|g| CalibrationTurnItem {
                root_dir: root,
                group: g,
            })
            .collect();

        let resp = compute_quota_calibration(
            &accounts_meta,
            &obs,
            &turns,
            None,
            &QuotaCalibrationRequest {
                tier: Some("all".into()),
                ..Default::default()
            },
            now_ms,
            true,
        );

        let pro_est = resp
            .tier_estimates
            .iter()
            .find(|t| t.tier == "pro")
            .expect("pro tier estimate");
        assert_eq!(pro_est.h5_usd, Some(30.0));
        assert_eq!(pro_est.weekly_usd, Some(100.0));
        assert!(!pro_est.is_shared_pool_detected);
        assert!(pro_est.neon_weekly_tokens.unwrap() > 30_000_000.0);

        let ult_est = resp
            .tier_estimates
            .iter()
            .find(|t| t.tier == "ultra")
            .expect("ultra tier estimate");
        assert!(ult_est.is_shared_pool_detected);
        assert!(ult_est.remote_drop_ratio >= 0.3);
        assert!((ult_est.h5_usd.unwrap() - 350.0).abs() < 2.0);
        assert!(ult_est.weekly_usd.unwrap() > 1_000.0);
        assert!(ult_est.neon_weekly_tokens.unwrap() > 300_000_000.0);

        let ult_acc = resp
            .account_breakdowns
            .iter()
            .find(|a| a.account_id == "ultra_1")
            .expect("ultra account breakdown");
        assert!(ult_acc.is_shared_carpool);
        // Active 5h window is [base + 7h, base + 12h], containing 1 solo local hour ($35 = 10% of $350)
        // plus 2 remote hours ($0 local), while weekly window contains all 3 solo hours ($105).
        assert_eq!(ult_acc.current_h5_total_used_pct, Some(51));
        assert!((ult_acc.current_h5_local_used_pct.unwrap() - 10.0).abs() < 1.0);
        assert!((ult_acc.current_h5_local_spend_usd - 35.0).abs() < 0.5);
        assert!((ult_acc.current_weekly_local_spend_usd - 105.0).abs() < 0.5);
    }

    #[test]
    fn carpool_active_account_not_stolen_by_idle_pro_ceiling_jitter_and_recovers_polling_gap() {
        // Reproduces real-world macOS failure mode:
        // 1. Ultra carpool account had pre-refill weekly usage on day -4 ($15) and dropped to 38%.
        // 2. Server performed a mid-cycle weekly quota refill back to 96% (keeping the same reset_at).
        // 3. Cockpit was closed during [07:00, 09:38] while local spent $30 on the active Ultra account;
        //    first poll at 09:38 sees Ultra 5h at 91%, then drops 91% -> 90% -> 89% during [09:38, 09:50]
        //    while local spends another $10.
        // 4. Simultaneously during [09:38, 09:50], two idle Pro accounts jitter 100% -> 99% -> 98% -> 99%
        //    (ceiling noise). Previously, non-carpool 2x weighting gave idle Pro score=4 > Ultra score=2,
        //    stealing the [09:38, 09:50] spend and leaving Ultra 5h at $0.00!
        let day_ms = 86_400_000i64;
        let hr_ms = 3_600_000i64;
        let min_ms = 60_000i64;
        let now_ms = TS_DEC_1_2026_MS + 24 * day_ms + 9 * hr_ms + 52 * min_ms; // 12-25 09:52
        let h5_start = TS_DEC_1_2026_MS + 24 * day_ms + 7 * hr_ms; // 12-25 07:00
        let h5_rst = h5_start + 5 * hr_ms; // 12-25 12:00
        let wk_start_raw = TS_DEC_1_2026_MS + 20 * day_ms + 9 * hr_ms + 48 * min_ms; // 12-21 09:48
        let wk_rst = wk_start_raw + 7 * day_ms; // 12-28 09:48
        let switched_at = TS_DEC_1_2026_MS + 22 * day_ms + 15 * hr_ms + 16 * min_ms; // 12-23 15:16

        let accounts_meta = vec![
            CalibrationAccountMeta {
                account_id: "pro_idle_1".into(),
                email: "pro1@example.com".into(),
                created_at: 1,
                tier_hint: Some("pro".into()),
                subscription_tier: Some("g1-pro-tier".into()),
            },
            CalibrationAccountMeta {
                account_id: "pro_idle_2".into(),
                email: "pro2@example.com".into(),
                created_at: 1,
                tier_hint: Some("pro".into()),
                subscription_tier: Some("g1-pro-tier".into()),
            },
            CalibrationAccountMeta {
                account_id: "ultra_carpool".into(),
                email: "ultra@example.com".into(),
                created_at: 1,
                tier_hint: Some("ultra".into()),
                subscription_tier: Some("g1-ultra-tier".into()),
            },
        ];

        let t_poll_0 = h5_start + 158 * min_ms; // 09:38
        let t_poll_1 = t_poll_0 + 2 * min_ms; // 09:40
        let t_poll_2 = t_poll_0 + 10 * min_ms; // 09:48
        let t_poll_3 = t_poll_0 + 12 * min_ms; // 09:50

        let mut obs = HashMap::new();
        obs.insert(
            "pro_idle_1".into(),
            AccountObservationSeries {
                weekly: vec![
                    (t_poll_0, 100, Some(wk_rst)),
                    (t_poll_1, 99, Some(wk_rst)),
                    (t_poll_2, 98, Some(wk_rst)),
                    (t_poll_3, 99, Some(wk_rst)),
                ],
                h5: vec![
                    (t_poll_0, 100, Some(h5_rst)),
                    (t_poll_1, 99, Some(h5_rst)),
                    (t_poll_2, 98, Some(h5_rst)),
                    (t_poll_3, 99, Some(h5_rst)),
                ],
                third_party: Vec::new(),
            },
        );
        obs.insert(
            "pro_idle_2".into(),
            AccountObservationSeries {
                weekly: vec![
                    (t_poll_0, 100, Some(wk_rst)),
                    (t_poll_1, 98, Some(wk_rst)),
                    (t_poll_2, 99, Some(wk_rst)),
                ],
                h5: vec![
                    (t_poll_0, 100, Some(h5_rst)),
                    (t_poll_1, 98, Some(h5_rst)),
                    (t_poll_2, 99, Some(h5_rst)),
                ],
                third_party: Vec::new(),
            },
        );
        // Ultra has prior remote/carpool history so it's detected as shared carpool,
        // plus a mid-cycle weekly refill (38% -> 96% with same wk_rst), plus 09:38..09:50 drops.
        let t_hist_1 = wk_start_raw + 30 * min_ms;
        let t_hist_2 = t_hist_1 + 30 * min_ms;
        let t_remote_1 = wk_start_raw + 4 * hr_ms;
        let t_remote_2 = t_remote_1 + 30 * min_ms;
        let t_remote_3 = wk_start_raw + 7 * hr_ms;
        let t_remote_4 = t_remote_3 + 30 * min_ms;
        let t_pre_refill = switched_at - 3 * min_ms;

        obs.insert(
            "ultra_carpool".into(),
            AccountObservationSeries {
                weekly: vec![
                    (t_hist_1, 98, Some(wk_rst)),
                    (t_hist_2, 95, Some(wk_rst)),
                    (t_pre_refill, 38, Some(wk_rst)),
                    // Mid-cycle server refill: 38% -> 96% keeping same wk_rst
                    (t_poll_0, 96, Some(wk_rst)),
                    (t_poll_2, 95, Some(wk_rst)),
                ],
                h5: vec![
                    (t_hist_1, 95, Some(t_hist_1 + 5 * hr_ms)),
                    (t_hist_2, 85, Some(t_hist_1 + 5 * hr_ms)),
                    // Remote carpool drops in isolated zero-spend hours
                    (t_remote_1, 90, Some(t_remote_1 + 5 * hr_ms)),
                    (t_remote_2, 80, Some(t_remote_1 + 5 * hr_ms)),
                    (t_remote_3, 80, Some(t_remote_1 + 5 * hr_ms)),
                    (t_remote_4, 70, Some(t_remote_1 + 5 * hr_ms)),
                    // Today's 5h window: Cockpit opened at 09:38 already at 91%
                    (t_poll_0, 91, Some(h5_rst)),
                    (t_poll_1, 90, Some(h5_rst)),
                    (t_poll_3, 89, Some(h5_rst)),
                ],
                third_party: Vec::new(),
            },
        );

        // Neon input = $3/1M => 5M = $15, 10M = $30, 3.3333M = $10
        let groups = vec![
            // Pre-refill spend on 12-21 ($15)
            make_group(t_hist_1 + 10 * min_ms, "gemini-4-neon-high", 5_000_000, 0, 0, 0),
            // Unpolled gap spend today at 08:30 ($30)
            make_group(h5_start + 90 * min_ms, "gemini-4-neon-high", 10_000_000, 0, 0, 0),
            // Active polled spend today at 09:44 ($10) during idle Pro ceiling jitter
            make_group(t_poll_0 + 6 * min_ms, "gemini-4-neon-high", 3_333_333, 0, 0, 0),
        ];
        let root = Path::new("/tmp");
        let turns: Vec<CalibrationTurnItem<'_>> = groups
            .iter()
            .map(|g| CalibrationTurnItem {
                root_dir: root,
                group: g,
            })
            .collect();

        let hint = ActiveAccountHint {
            account_id: "ultra_carpool".into(),
            since_ms: Some(switched_at),
        };

        let resp = compute_quota_calibration_with_hint(
            &accounts_meta,
            &obs,
            &turns,
            None,
            Some(&hint),
            &QuotaCalibrationRequest {
                tier: Some("all".into()),
                ..Default::default()
            },
            now_ms,
            true,
        );

        let ult_acc = resp
            .account_breakdowns
            .iter()
            .find(|a| a.account_id == "ultra_carpool")
            .expect("ultra carpool breakdown");
        assert!(ult_acc.is_shared_carpool);
        assert_eq!(ult_acc.current_h5_total_used_pct, Some(11));
        // Both the $30 unpolled startup gap AND the $10 during idle Pro jitter belong to Ultra!
        assert!(
            (ult_acc.current_h5_local_spend_usd - 40.0).abs() < 0.5,
            "expected ~$40 in current 5h window, got {}",
            ult_acc.current_h5_local_spend_usd
        );
        // Mid-cycle weekly refill excludes the pre-refill $15 from current weekly pool usage!
        assert!(
            (ult_acc.current_weekly_local_spend_usd - 40.0).abs() < 0.5,
            "expected ~$40 in post-refill weekly window, got {}",
            ult_acc.current_weekly_local_spend_usd
        );
        // 7d total still includes all $55 ($15 + $30 + $10) attributed to Ultra
        assert!(
            (ult_acc.last_7d_local_spend_usd - 55.0).abs() < 0.5,
            "expected ~$55 in 7d total, got {}",
            ult_acc.last_7d_local_spend_usd
        );

        // Idle Pro accounts must NOT steal any spend from Ultra via ceiling jitter
        for pro_id in ["pro_idle_1", "pro_idle_2"] {
            let pro_acc = resp
                .account_breakdowns
                .iter()
                .find(|a| a.account_id == pro_id)
                .expect("pro breakdown");
            assert_eq!(pro_acc.current_h5_local_spend_usd, 0.0);
        }
    }

    #[test]
    fn estimate_requires_current_cycle_evidence_and_a_unique_owner() {
        let hint = ActiveAccountHint { account_id: "a".into(), since_ms: Some(20) };
        let mut obs = HashMap::from([("a".into(), AccountObservationSeries {
            weekly: vec![(10, 30, None)],
            h5: vec![(100, 100, Some(18_000_000)), (120, 93, Some(18_000_000))],
            third_party: vec![],
        })]);
        assert_eq!(startup_gap(Some(&hint), &obs, 130), None);
        obs.get_mut("a").unwrap().h5[0].1 = 94;
        let gap = startup_gap(Some(&hint), &obs, 130);
        assert_eq!(gap, Some(20..100));
        assert_eq!(startup_gap(Some(&hint), &obs, 18_000_000), None);
        let mut attribution = AccountFallbackAttribution {
            active_hint: Some(hint), startup_gap: gap, ..Default::default()
        };
        assert_eq!(attribution.resolve_owner(10), None);
        assert_eq!(attribution.resolve_owner(40), Some("a"));
        assert_eq!(attribution.resolve_owner(101), None);
        for (id, drop) in [("b", 5), ("c", 3)] {
            attribution.sessions_by_acc.insert(id.into(), merge_drop_sessions(vec![(20, 60, drop, 90, 85)], 0));
        }
        assert_eq!(attribution.resolve_owner(40), Some("b"));
        attribution.sessions_by_acc.get_mut("c").unwrap()[0].drop_pct = 5;
        assert_eq!(attribution.resolve_owner(40), None);
    }
}
