//! Pure quota selection for Codex badges; product shares are not unified limits.
use crate::models::grok::GrokQuota;

fn remaining(used_percent: f64) -> Option<i64> {
    used_percent
        .is_finite()
        .then(|| (100.0 - used_percent.clamp(0.0, 100.0).floor()) as i64)
}

pub(super) fn quota_lines(quota: &GrokQuota, shared_label: &str) -> Vec<(String, i64)> {
    if quota.is_unified_billing_user == Some(true) {
        let used_percent =
            quota
                .weekly_limit_percent
                .or_else(|| match (quota.weekly_used, quota.weekly_total) {
                    (Some(used), Some(total)) if total > 0.0 => Some(used / total * 100.0),
                    _ => None,
                });
        return used_percent
            .and_then(remaining)
            .map(|value| vec![(shared_label.to_string(), value)])
            .unwrap_or_default();
    }
    quota
        .products
        .iter()
        .filter_map(|product| {
            let normalized = product
                .product
                .chars()
                .filter(|ch| ch.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase();
            if normalized != "grokbuild" && normalized != "productgrokbuild" {
                return None;
            }
            let used_percent = product.usage_percent.or_else(|| {
                match (product.used, product.total, product.remaining) {
                    (Some(used), Some(total), _) if total > 0.0 => Some(used / total * 100.0),
                    (_, Some(total), Some(left)) if total > 0.0 => {
                        Some((total - left) / total * 100.0)
                    }
                    _ => None,
                }
            })?;
            remaining(used_percent).map(|value| (product.product.clone(), value))
        })
        .collect()
}
