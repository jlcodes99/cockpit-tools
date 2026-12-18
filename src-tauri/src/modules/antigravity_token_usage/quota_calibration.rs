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
    meta.tier_hint.clone().unwrap_or_else(|| "unknown".to_string())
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
        ("gemini-4-helium", "Gemini 4 Helium"),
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

pub(crate) fn compute_quota_calibration(
    accounts_meta: &[CalibrationAccountMeta],
    obs_by_acc: &HashMap<String, AccountObservationSeries>,
    turns: &[CalibrationTurnItem<'_>],
    spans: Option<&account_usage_attribution::Spans>,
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
            let use_attr =
                spans.is_some_and(|sp| should_use_attributed_turns(sp, window_turns));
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
                "3p-weekly" => collected.third_party.push((observed_at, remaining, reset_at)),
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

    Ok(compute_quota_calibration(
        &accounts_meta,
        &obs_by_acc,
        &turn_items,
        spans.as_ref(),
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
        assert_eq!(single_unattributed.eras.last().unwrap().best_weekly_usd, None);
        assert_eq!(single_unattributed.eras.last().unwrap().confidence, "low");
    }

    #[test]
    fn current_cycle_crossing_price_transition_uses_now_pricing_for_remaining_tokens_and_never_guesses_unknown_tier() {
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
}
