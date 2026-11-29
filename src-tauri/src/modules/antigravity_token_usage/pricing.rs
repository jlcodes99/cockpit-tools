//! Reference API cost estimator for Antigravity local token usage.
//!
//! Computes API-equivalent reference costs (USD) and prompt-cache savings from
//! `ExactTokenTotals` without double-counting `thinking_tokens`
//! (since `ExactTokenTotals.output_tokens` already excludes `thinking_tokens`).

use super::types::ExactTokenTotals;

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

/// Resolves reference API pricing rates (USD per 1M tokens) by canonical `model_id`.
///
/// Rates follow official Google Gemini, Anthropic Claude, and OpenAI reference pricing:
/// - Prompt-cache reads use each tier's official discounted rate (10% for Claude 4.x / Gemini 2.5–3,
///   5% for Claude 5.5 / Gemini 4 implicit caching).
/// - Claude cache writes use the 5-minute TTL rate (1.25x base input).
/// - Thinking tokens are billed at the model's output token rate (combined with `output_tokens`).
pub fn resolve_model_pricing(model_id: &str) -> ModelPricingRate {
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
        // Gemini 4 Argon / Carbon & Argon/Carbon Orchestrator standard API rate (effective Dec 1, 2026)
        ModelPricingRate::new(4.00, 20.00, 0.20, 4.00)
    } else if lower.contains("neon") {
        // Gemini 4 Neon & Neon Orchestrator reference API rate
        ModelPricingRate::new(3.00, 15.00, 0.15, 3.00)
    } else if lower.contains("hydrogen") || lower.contains("flash-worker") {
        // Gemini 4 Hydrogen & M669 Hydrogen Orchestrator worker reference API rate
        ModelPricingRate::new(1.50, 7.50, 0.075, 1.50)
    } else if lower.contains("pro-orchestrator") {
        // Default Gemini Pro Orchestrator (M667) planner tier (aligned with Argon/Carbon)
        ModelPricingRate::new(4.00, 20.00, 0.20, 4.00)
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
        // Gemini 3.8 Flash introductory API rate (through Dec 31, 2026; $1.50 / $7.50 / $0.15 from Jan 1, 2027)
        ModelPricingRate::new(0.75, 3.75, 0.075, 0.75)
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

/// Returns `(estimated_cost_usd, cache_savings_usd)` for exact API-reported token counts.
pub fn estimate_exact_cost_usd(model_id: &str, exact: &ExactTokenTotals) -> (f64, f64) {
    let rate = resolve_model_pricing(model_id);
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
    fn calculates_cost_and_cache_savings_without_double_counting_thinking() {
        let exact = ExactTokenTotals {
            input_tokens: 100_000,
            output_tokens: 20_000,
            thinking_tokens: 10_000,
            cache_read_tokens: 400_000,
            cache_write_tokens: 0,
            total_tokens: 530_000,
        };
        let (cost, savings) = estimate_exact_cost_usd("gemini-4-hydrogen-xhigh", &exact);
        // input: 0.1 * 1.50 = 0.15
        // output + thinking: 0.03 * 7.50 = 0.225
        // cache_read: 0.4 * 0.075 = 0.03
        // total = 0.405, savings = 0.4 * (1.50 - 0.075) = 0.57
        assert_eq!(cost, 0.405);
        assert_eq!(savings, 0.57);
    }
}
