//! Reference API cost estimator for Antigravity local token usage.
//!
//! Computes API-equivalent reference costs (USD) and prompt-cache savings from
//! `ExactTokenTotals` without double-counting `thinking_tokens`
//! (since `ExactTokenTotals.output_tokens` already excludes `thinking_tokens`).

use super::types::ExactTokenTotals;

/// `2026-12-01T00:00:00Z` in UTC milliseconds (Gemini 4 Argon/Carbon introductory 50% rate ends).
pub const TS_DEC_1_2026_MS: i64 = 1_796_083_200_000;
/// `2027-01-01T00:00:00Z` in UTC milliseconds (Gemini 3.8 Flash introductory rate ends).
pub const TS_JAN_1_2027_MS: i64 = 1_798_761_600_000;
/// `2027-01-12T00:00:00Z` in UTC milliseconds (Gemini 4 Neon/Hydrogen and Gemini Helium cache-write billing begins).
pub const TS_JAN_12_2027_MS: i64 = 1_799_712_000_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelPricingRate {
    pub input_usd_per_million: f64,
    pub output_usd_per_million: f64,
    pub cache_read_usd_per_million: f64,
    pub cache_write_usd_per_million: f64,
}

impl ModelPricingRate {
    const fn new(
        input_usd_per_million: f64,
        output_usd_per_million: f64,
        cache_read_usd_per_million: f64,
        cache_write_usd_per_million: f64,
    ) -> Self {
        Self {
            input_usd_per_million,
            output_usd_per_million,
            cache_read_usd_per_million,
            cache_write_usd_per_million,
        }
    }
}

/// Resolves reference API pricing rates (USD per 1M tokens) by canonical `model_id`
/// using the current baseline schedule (without timestamp-specific historical adjustments).
pub fn resolve_model_pricing(model_id: &str) -> ModelPricingRate {
    resolve_model_pricing_at(model_id, None)
}

/// Resolves time-aware reference API pricing rates (USD per 1M tokens) by canonical `model_id`
/// and optional UTC timestamp in milliseconds.
///
/// Rates follow official Google Gemini, Anthropic Claude, and OpenAI reference pricing:
/// - Prompt-cache reads use each tier's official discounted rate (10% for Claude 4.x / Gemini 2.5–3,
///   5% for Claude 5.5 / Gemini 4 implicit caching).
/// - Claude cache writes use the 5-minute TTL rate (1.25x base input).
/// - Gemini 4 Argon / Carbon / Pro-Orchestrator had a 50% introductory rate ($2/$10/$0.10)
///   before `2026-12-01T00:00:00Z`, switching to $4/$20/$0.20 from `2026-12-01T00:00:00Z`.
/// - Gemini 4 Neon / Hydrogen implicit caching does not bill cache writes before `2027-01-12T00:00:00Z`,
///   and bills $3.75 / $1.875 per 1M cache-write tokens thereafter.
/// - Gemini 3.8 Flash uses its introductory rate ($0.75/$3.75/$0.075) before `2027-01-01T00:00:00Z`,
///   and $1.50/$7.50/$0.15 thereafter.
/// - Thinking tokens are billed at the model's output token rate (combined with `output_tokens`).
pub fn resolve_model_pricing_at(model_id: &str, ts_ms: Option<i64>) -> ModelPricingRate {
    let lower = model_id.trim().to_ascii_lowercase();

    if lower.starts_with("claude-opus-5-5") {
        // Claude Opus 5.5 reference API rate ($4 / $20, 5% cache read, 1.25x 5m cache write)
        ModelPricingRate::new(4.00, 20.00, 0.20, 5.00)
    } else if lower.starts_with("claude-opus-4-5") || lower.starts_with("claude-opus-4-6") {
        // Claude Opus 4.5 / 4.6 reference API rate
        ModelPricingRate::new(5.00, 25.00, 0.50, 6.25)
    } else if lower.starts_with("claude-opus-4") {
        // Claude Opus 4 / 4.1 reference API rate
        ModelPricingRate::new(15.00, 75.00, 1.50, 18.75)
    } else if lower.starts_with("claude-opus-") {
        ModelPricingRate::new(4.00, 20.00, 0.20, 5.00)
    } else if lower.starts_with("claude-sonnet-5-5") {
        // Claude Sonnet 5.5 reference API rate ($2 / $10, 5% cache read, 1.25x 5m cache write)
        ModelPricingRate::new(2.00, 10.00, 0.10, 2.50)
    } else if lower.starts_with("claude-sonnet-") {
        // Claude Sonnet 4 / 4.5 / 4.6 reference API rate
        ModelPricingRate::new(3.00, 15.00, 0.30, 3.75)
    } else if lower.starts_with("claude-haiku-") {
        // Claude Haiku 4.5 reference API rate
        ModelPricingRate::new(1.00, 5.00, 0.10, 1.25)
    } else if lower.contains("argon") || lower.contains("carbon") {
        if ts_ms.is_some_and(|ts| ts < TS_DEC_1_2026_MS) {
            // Gemini 4 Argon / Carbon 50% introductory rate (before Dec 1, 2026)
            ModelPricingRate::new(2.00, 10.00, 0.10, 0.0)
        } else {
            // Gemini 4 Argon / Carbon standard API rate (effective Dec 1, 2026)
            ModelPricingRate::new(4.00, 20.00, 0.20, 0.0)
        }
    } else if lower.contains("neon") {
        let cache_write = if ts_ms.is_some_and(|ts| ts >= TS_JAN_12_2027_MS) {
            3.75
        } else {
            0.0
        };
        ModelPricingRate::new(3.00, 15.00, 0.15, cache_write)
    } else if lower.contains("hydrogen") || lower.contains("helium") || lower.contains("flash-worker") {
        let cache_write = if ts_ms.is_some_and(|ts| ts >= TS_JAN_12_2027_MS) {
            1.875
        } else {
            0.0
        };
        ModelPricingRate::new(1.50, 7.50, 0.075, cache_write)
    } else if lower.contains("pro-orchestrator") {
        if ts_ms.is_some_and(|ts| ts < TS_DEC_1_2026_MS) {
            ModelPricingRate::new(2.00, 10.00, 0.10, 0.0)
        } else {
            ModelPricingRate::new(4.00, 20.00, 0.20, 0.0)
        }
    } else if lower.contains("3.1-pro") || lower.contains("3-pro") {
        // Gemini 3 Pro / 3.1 Pro (<=200K context) reference API rate
        ModelPricingRate::new(2.00, 12.00, 0.20, 2.00)
    } else if lower.contains("2.5-pro") {
        // Gemini 2.5 Pro (<=200K context) reference API rate
        ModelPricingRate::new(1.25, 10.00, 0.125, 1.25)
    } else if lower.contains("2.5-flash-lite") {
        // Gemini 2.5 Flash-Lite reference API rate
        ModelPricingRate::new(0.10, 0.40, 0.01, 0.10)
    } else if lower.contains("3.1-flash-lite") || lower.contains("3-flash-lite") {
        // Gemini 3.1 Flash-Lite reference API rate
        ModelPricingRate::new(0.25, 1.50, 0.025, 0.25)
    } else if lower.contains("3.8-flash") {
        if ts_ms.is_some_and(|ts| ts >= TS_JAN_1_2027_MS) {
            // Gemini 3.8 Flash standard API rate (from Jan 1, 2027)
            ModelPricingRate::new(1.50, 7.50, 0.15, 0.0)
        } else {
            // Gemini 3.8 Flash introductory API rate (through Dec 31, 2026)
            ModelPricingRate::new(0.75, 3.75, 0.075, 0.0)
        }
    } else if lower.contains("3.1-flash") || lower.contains("3-flash") {
        // Gemini 3 Flash reference API rate
        ModelPricingRate::new(0.50, 3.00, 0.05, 0.50)
    } else if lower.starts_with("gpt-oss-120b") {
        // Open-weight GPT-OSS 120B hosted API reference rate
        ModelPricingRate::new(0.15, 0.60, 0.075, 0.15)
    } else if lower.starts_with("gpt-") {
        ModelPricingRate::new(0.50, 1.50, 0.05, 0.50)
    } else {
        // Default / Gemini 2.5 Flash / worker tier reference API rate
        ModelPricingRate::new(0.30, 2.50, 0.03, 0.30)
    }
}

#[inline]
fn round_usd(val: f64) -> f64 {
    if !val.is_finite() || val <= 0.0 {
        0.0
    } else {
        (val * 10_000.0).round() / 10_000.0
    }
}

/// Returns `(estimated_cost_usd, cache_savings_usd)` for exact API-reported token counts
/// using the baseline schedule.
pub fn estimate_exact_cost_usd(model_id: &str, exact: &ExactTokenTotals) -> (f64, f64) {
    estimate_exact_cost_usd_at(model_id, exact, None)
}

/// Returns `(estimated_cost_usd, cache_savings_usd)` for exact API-reported token counts
/// evaluated at an optional UTC timestamp (milliseconds).
pub fn estimate_exact_cost_usd_at(
    model_id: &str,
    exact: &ExactTokenTotals,
    ts_ms: Option<i64>,
) -> (f64, f64) {
    let rate = resolve_model_pricing_at(model_id, ts_ms);
    let combined_output = exact.output_tokens.saturating_add(exact.thinking_tokens);

    let input_cost = (exact.input_tokens as f64) * rate.input_usd_per_million / 1_000_000.0;
    let output_cost = (combined_output as f64) * rate.output_usd_per_million / 1_000_000.0;
    let cache_read_cost =
        (exact.cache_read_tokens as f64) * rate.cache_read_usd_per_million / 1_000_000.0;
    let cache_write_cost =
        (exact.cache_write_tokens as f64) * rate.cache_write_usd_per_million / 1_000_000.0;

    let total_cost = input_cost + output_cost + cache_read_cost + cache_write_cost;
    let savings = (exact.cache_read_tokens as f64)
        * (rate.input_usd_per_million - rate.cache_read_usd_per_million).max(0.0)
        / 1_000_000.0;

    (round_usd(total_cost), round_usd(savings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carbon_and_argon_follow_dec_1_2026_price_transition() {
        let before = TS_DEC_1_2026_MS - 1_000;
        let at_cutoff = TS_DEC_1_2026_MS;

        let rate_before = resolve_model_pricing_at("gemini-4-carbon-high", Some(before));
        assert_eq!(rate_before, ModelPricingRate::new(2.00, 10.00, 0.10, 0.0));

        let rate_after = resolve_model_pricing_at("gemini-4-carbon-high", Some(at_cutoff));
        assert_eq!(rate_after, ModelPricingRate::new(4.00, 20.00, 0.20, 0.0));

        let exact = ExactTokenTotals {
            input_tokens: 1_000_000,
            output_tokens: 0,
            thinking_tokens: 0,
            cache_read_tokens: 0,
            cache_write_tokens: 500_000,
            total_tokens: 1_500_000,
        };
        assert_eq!(
            estimate_exact_cost_usd_at("gemini-4-argon-high", &exact, Some(before)).0,
            2.0
        );
        assert_eq!(
            estimate_exact_cost_usd_at("gemini-4-argon-high", &exact, Some(at_cutoff)).0,
            4.0
        );
    }

    #[test]
    fn flash_38_and_gemini4_cache_write_follow_jan_2027_transitions() {
        let flash_before = resolve_model_pricing_at("gemini-3.8-flash", Some(TS_JAN_1_2027_MS - 1));
        assert_eq!(flash_before, ModelPricingRate::new(0.75, 3.75, 0.075, 0.0));

        let flash_after = resolve_model_pricing_at("gemini-3.8-flash", Some(TS_JAN_1_2027_MS));
        assert_eq!(flash_after, ModelPricingRate::new(1.50, 7.50, 0.15, 0.0));

        let neon_before =
            resolve_model_pricing_at("gemini-4-neon-high", Some(TS_JAN_12_2027_MS - 1));
        assert_eq!(neon_before.cache_write_usd_per_million, 0.0);

        let neon_after = resolve_model_pricing_at("gemini-4-neon-high", Some(TS_JAN_12_2027_MS));
        assert_eq!(neon_after.cache_write_usd_per_million, 3.75);

        let hydro_after =
            resolve_model_pricing_at("gemini-4-hydrogen-high", Some(TS_JAN_12_2027_MS));
        assert_eq!(hydro_after.cache_write_usd_per_million, 1.875);
    }

    #[test]
    fn helium_uses_reference_api_rate_not_default_fallback() {
        assert_eq!(
            resolve_model_pricing("gemini-4-helium-high"),
            ModelPricingRate::new(1.50, 7.50, 0.075, 0.0)
        );
        assert_eq!(
            resolve_model_pricing_at("gemini-helium", Some(TS_JAN_12_2027_MS - 1)),
            ModelPricingRate::new(1.50, 7.50, 0.075, 0.0)
        );
        assert_eq!(
            resolve_model_pricing_at("gemini-4-helium-xhigh", Some(TS_JAN_12_2027_MS)),
            ModelPricingRate::new(1.50, 7.50, 0.075, 1.875)
        );
    }
}
