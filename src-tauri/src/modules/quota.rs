use crate::models::{CreditInfo, QuotaData};
use crate::modules;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Serialize, Deserialize)]
struct QuotaResponse {
    models: std::collections::HashMap<String, ModelInfo>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ModelInfo {
    #[serde(rename = "displayName")]
    display_name: Option<String>,
    #[serde(rename = "quotaInfo")]
    quota_info: Option<QuotaInfo>,
}

#[derive(Debug, Serialize, Deserialize)]
struct QuotaInfo {
    #[serde(rename = "remainingFraction")]
    remaining_fraction: Option<f64>,
    #[serde(rename = "resetTime")]
    reset_time: Option<String>,
}

pub(crate) fn is_tos_denial(message: &str) -> bool {
    message.to_ascii_lowercase().contains("this service has been disabled in this account for violation of terms of service")
}

pub(crate) fn is_explicit_quota_denial(reason: Option<&str>, validation_url: Option<&str>) -> bool {
    matches!(reason, Some("VALIDATION_REQUIRED" | "SUBSCRIPTION_REQUIRED" | "TOS_VIOLATION"))
        || validation_url.is_some_and(|url| !url.trim().is_empty())
}

pub fn format_google_validation_url(raw_url: &str, email: &str) -> String {
    let email = email.trim();
    if raw_url.trim().is_empty() || email.is_empty() {
        return raw_url.to_string();
    }

    match url::Url::parse(raw_url) {
        Ok(mut parsed) => {
            let host = match parsed.host_str() {
                Some(h) => h.to_ascii_lowercase(),
                None => return raw_url.to_string(),
            };
            let is_google_host = host == "accounts.google.com"
                || host == "google.com"
                || host.ends_with(".google.com");
            if !is_google_host {
                return raw_url.to_string();
            }

            let mut pairs: Vec<(String, String)> = parsed.query_pairs().into_owned().collect();
            let has_valid_authuser = pairs.iter().any(|(k, v)| {
                k == "authuser"
                    && !v.trim().is_empty()
                    && !v.trim().chars().all(|c| c.is_ascii_digit())
            });
            let has_login_hint = pairs
                .iter()
                .any(|(k, v)| k == "login_hint" && !v.trim().is_empty());
            let has_email = pairs
                .iter()
                .any(|(k, v)| k == "Email" && !v.trim().is_empty());

            if !has_valid_authuser {
                pairs.retain(|(k, _)| k != "authuser");
                pairs.push(("authuser".to_string(), email.to_string()));
            }
            if !has_login_hint {
                pairs.retain(|(k, _)| k != "login_hint");
                pairs.push(("login_hint".to_string(), email.to_string()));
            }
            if !has_email {
                pairs.retain(|(k, _)| k != "Email");
                pairs.push(("Email".to_string(), email.to_string()));
            }

            parsed.query_pairs_mut().clear().extend_pairs(pairs);
            parsed.to_string()
        }
        Err(_) => raw_url.to_string(),
    }
}

fn build_quota_data_from_response(
    quota_response: QuotaResponse,
    subscription_tier: Option<String>,
    credits: Vec<CreditInfo>,
    quota_summary: Option<serde_json::Value>,
    is_gcp_tos: Option<bool>,
    project_id: Option<String>,
) -> QuotaData {
    let mut quota_data = QuotaData::new();
    quota_data.quota_summary_groups = quota_summary
        .as_ref()
        .and_then(crate::models::quota::QuotaSummaryGroup::parse);
    quota_data.quota_summary_stale = quota_data.quota_summary_groups.is_none();
    if !quota_data.quota_summary_stale {
        quota_data.quota_summary_updated_at = Some(quota_data.last_updated);
    }

    for (name, info) in quota_response.models {
        let display_name = info
            .display_name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        if let Some(quota_info) = info.quota_info {
            let percentage = quota_info
                .remaining_fraction
                .map(|f| (f * 100.0) as i32)
                .unwrap_or(0);
            let reset_time = quota_info.reset_time.unwrap_or_default();
            if name.contains("gemini") || name.contains("claude") {
                quota_data.add_model(name, display_name, percentage, reset_time);
            }
        }
    }

    if let Some(summary) = quota_summary {
        if let Some(groups) = summary.get("groups").and_then(|v| v.as_array()) {
            for group in groups {
                if let Some(buckets) = group.get("buckets").and_then(|v| v.as_array()) {
                    for bucket in buckets {
                        let bucket_id = bucket
                            .get("bucketId")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        let display_name = bucket
                            .get("displayName")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        let remaining_fraction =
                            bucket.get("remainingFraction").and_then(|v| v.as_f64());
                        let reset_time = bucket
                            .get("resetTime")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());

                        if let (Some(id), Some(fraction)) = (bucket_id, remaining_fraction) {
                            quota_data.models.push(crate::models::quota::ModelQuota {
                                name: id,
                                display_name,
                                percentage: (fraction * 100.0) as i32,
                                reset_time: reset_time.unwrap_or_default(),
                                summary_exhausted: Some(fraction == 0.0),
                            });
                        }
                    }
                }
            }
        }
    }

    quota_data.subscription_tier = subscription_tier;
    quota_data.credits = credits;
    quota_data.is_gcp_tos = is_gcp_tos;
    quota_data.project_id = project_id;
    quota_data
}

pub(crate) struct ComposerQuotaSnapshot {
    pub complete: bool,
    pub email: Option<String>,
    pub quota: QuotaData,
}

pub(crate) fn quota_data_from_composer_snapshot(
    summary: Option<&serde_json::Value>,
    status: Option<&serde_json::Value>,
) -> Option<ComposerQuotaSnapshot> {
    let summary_body = summary
        .and_then(|value| value.get("response").or(Some(value)))
        .filter(|value| !value.is_null())
        .cloned();
    let status_root = status
        .and_then(|value| value.get("userStatus").or(Some(value)))
        .filter(|value| !value.is_null());

    let email = status_root
        .and_then(|root| {
            root.get("email").and_then(Value::as_str).or_else(|| {
                root.get("userInfo")
                    .and_then(|info| info.get("email"))
                    .and_then(Value::as_str)
            })
        })
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let subscription_tier = status_root
        .and_then(|root| {
            root.get("userTier")
                .and_then(|tier| tier.get("id").or_else(|| tier.get("name")))
                .or_else(|| {
                    root.get("planStatus")
                        .and_then(|plan| plan.get("planInfo"))
                        .and_then(|info| info.get("planName"))
                })
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("unknown"))
        .map(str::to_string);

    let mut models = std::collections::HashMap::new();
    let mut model_quotas_valid = true;
    if let Some(configs) = status_root
        .and_then(|root| root.get("cascadeModelConfigData"))
        .and_then(|data| data.get("clientModelConfigs"))
        .and_then(Value::as_array)
    {
        for config in configs {
            let Some(quota_info) = config.get("quotaInfo") else {
                continue;
            };
            let reset_time = quota_info
                .get("resetTime")
                .and_then(Value::as_str)
                .map(str::to_string);
            let display_name = config
                .get("label")
                .or_else(|| config.get("modelDisplayName"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            let Some(raw_id) = config
                .get("modelOrAlias")
                .and_then(|model| model.get("model").or_else(|| model.get("alias")))
                .or_else(|| config.get("modelId"))
                .or_else(|| config.get("model"))
                .or_else(|| config.get("label"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            let lower_id = raw_id.to_ascii_lowercase();
            let lower_label = display_name.as_deref().unwrap_or("").to_ascii_lowercase();
            let is_relevant = lower_id.contains("gemini")
                || lower_id.contains("claude")
                || lower_label.contains("gemini")
                || lower_label.contains("claude")
                || lower_label.contains("gpt");
            if !is_relevant {
                continue;
            }
            let Some(remaining_fraction) =
                quota_info.get("remainingFraction").and_then(Value::as_f64)
            else {
                model_quotas_valid = false;
                continue;
            };
            model_quotas_valid &= (0.0..=1.0).contains(&remaining_fraction);
            let key = if lower_id.contains("gemini") || lower_id.contains("claude") {
                lower_id
            } else if let Some(label) = display_name.as_deref() {
                label.to_ascii_lowercase().replace(' ', "-")
            } else {
                lower_id
            };
            models.insert(
                key,
                ModelInfo {
                    display_name,
                    quota_info: Some(QuotaInfo {
                        remaining_fraction: Some(remaining_fraction),
                        reset_time,
                    }),
                },
            );
        }
    }

    let model_quotas_complete = model_quotas_valid && !models.is_empty();
    let summary_buckets_valid = summary_body
        .as_ref()
        .and_then(|summary| summary.get("groups"))
        .and_then(Value::as_array)
        .is_some_and(|groups| {
            groups.iter().all(|group| {
                group
                    .get("buckets")
                    .and_then(Value::as_array)
                    .is_some_and(|buckets| {
                        !buckets.is_empty()
                            && buckets.iter().all(|bucket| {
                                bucket
                                    .get("remainingFraction")
                                    .and_then(Value::as_f64)
                                    .is_some_and(|fraction| (0.0..=1.0).contains(&fraction))
                            })
                    })
            })
        });
    let quota = build_quota_data_from_response(
        QuotaResponse { models },
        subscription_tier,
        Vec::new(),
        summary_body,
        None,
        None,
    );
    if quota.models.is_empty() && quota.quota_summary_groups.is_none() {
        return None;
    }
    let complete = model_quotas_complete
        && summary_buckets_valid
        && quota
            .quota_summary_groups
            .as_ref()
            .is_some_and(|groups| !groups.is_empty());
    Some(ComposerQuotaSnapshot {
        complete,
        email,
        quota,
    })
}

#[derive(Debug, Clone, serde::Deserialize)]
pub(crate) struct AntigravityQuotaWindowSpec {
    pub id: String,
    pub model: String,
    pub weekly: bool,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedAntigravityWindow {
    pub canonical_id: String,
    pub raw_id: String,
    pub label: String,
    pub percentage: i32,
    pub reset_time: String,
    pub sort_rank: usize,
    pub aliases: Vec<String>,
}

pub(crate) fn antigravity_quota_windows() -> &'static [AntigravityQuotaWindowSpec] {
    static WINDOWS: std::sync::OnceLock<Vec<AntigravityQuotaWindowSpec>> =
        std::sync::OnceLock::new();
    WINDOWS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../src/utils/antigravityQuotaWindows.json"))
            .expect("valid Antigravity quota windows")
    })
}

pub(crate) fn translate_quota_label_or(lang: &str, key: &str, fallback: &str) -> String {
    let translated = crate::modules::i18n::translate(lang, key, &[]);
    if translated != key {
        translated
    } else {
        fallback.to_string()
    }
}

pub(crate) fn format_antigravity_window_label(lang: &str, title: &str, period: &str) -> String {
    let period = period.trim();
    if period.is_empty() {
        return title.to_string();
    }
    let localized = if period.eq_ignore_ascii_case("weekly") {
        translate_quota_label_or(lang, "common.quota.weeklyWindow", "Weekly")
    } else {
        period.to_string()
    };
    format!("{title} ({localized})")
}

impl AntigravityQuotaWindowSpec {
    pub(crate) fn find<'a>(&self, quota: &'a QuotaData) -> Option<&'a crate::models::quota::ModelQuota> {
        self.aliases.iter().find_map(|alias| {
            quota
                .models
                .iter()
                .find(|model| model.name.eq_ignore_ascii_case(alias))
        })
    }

    pub(crate) fn matches_metric(&self, metric: &str) -> bool {
        self.id.eq_ignore_ascii_case(metric)
            || self
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(metric))
    }

    pub(crate) fn label(&self, lang: &str) -> String {
        format_antigravity_window_label(lang, &self.model, if self.weekly { "weekly" } else { "5h" })
    }
}

fn find_known_antigravity_window(
    canonical_id: &str,
    raw_id: &str,
) -> Option<(usize, &'static AntigravityQuotaWindowSpec)> {
    antigravity_quota_windows()
        .iter()
        .enumerate()
        .find(|(_, window)| {
            window.id.eq_ignore_ascii_case(canonical_id)
                || window
                    .aliases
                    .iter()
                    .any(|alias| alias.eq_ignore_ascii_case(raw_id))
        })
}

pub(crate) fn resolve_antigravity_summary_windows(
    lang: &str,
    quota: &QuotaData,
) -> Vec<ResolvedAntigravityWindow> {
    let effective = quota.effective_now();
    let windows = antigravity_quota_windows();
    if let Some(groups) = effective.quota_summary_groups.as_ref() {
        let mut resolved = Vec::new();
        let mut seen_ids = std::collections::HashSet::new();
        for group in crate::models::quota::QuotaSummaryGroup::without_retired_argon(groups.clone())
        {
            for window in group.windows {
                let canonical = window.canonical_id();
                let known = find_known_antigravity_window(&canonical, &window.id);
                let dedup_id = known
                    .map(|(_, entry)| entry.id.clone())
                    .unwrap_or_else(|| canonical.clone());
                if !seen_ids.insert(dedup_id.to_ascii_lowercase()) {
                    continue;
                }
                let (label, sort_rank, aliases) = if let Some((rank, entry)) = known {
                    (entry.label(lang), rank, entry.aliases.clone())
                } else {
                    (
                        format_antigravity_window_label(lang, &group.name, &window.period),
                        usize::MAX,
                        vec![window.id.clone()],
                    )
                };
                let reset_time = if !window.reset_time.is_empty() {
                    window.reset_time
                } else {
                    effective
                        .models
                        .iter()
                        .find(|model| model.name.eq_ignore_ascii_case(&window.id))
                        .map(|model| model.reset_time.clone())
                        .unwrap_or_default()
                };
                resolved.push(ResolvedAntigravityWindow {
                    canonical_id: dedup_id,
                    raw_id: window.id,
                    label,
                    percentage: window.percentage.clamp(0, 100),
                    reset_time,
                    sort_rank,
                    aliases,
                });
            }
        }
        resolved.sort_by_key(|item| item.sort_rank);
        return resolved;
    }

    windows
        .iter()
        .enumerate()
        .filter_map(|(rank, window)| {
            let model = window.find(&effective)?;
            Some(ResolvedAntigravityWindow {
                canonical_id: window.id.clone(),
                raw_id: model.name.clone(),
                label: window.label(lang),
                percentage: model.percentage.clamp(0, 100),
                reset_time: model.reset_time.clone(),
                sort_rank: rank,
                aliases: window.aliases.clone(),
            })
        })
        .collect()
}

impl ResolvedAntigravityWindow {
    pub(crate) fn matches_metric(&self, metric: &str) -> bool {
        self.canonical_id.eq_ignore_ascii_case(metric)
            || self.raw_id.eq_ignore_ascii_case(metric)
            || self
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(metric))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SummaryBucketFamily {
    Claude,
    Gemini,
    Carbon,
}

pub(super) fn summary_bucket_family(name: &str) -> Option<SummaryBucketFamily> {
    use SummaryBucketFamily::*;
    match name {
        "3p-5h" | "claude:5h" | "3p-weekly" | "claude:weekly" => Some(Claude),
        "gemini-5h" | "gemini:5h" | "gemini-weekly" | "gemini:weekly" => Some(Gemini),
        "carbon:weekly" | "gemini-carbon-wtu-weekly" => Some(Carbon),
        _ => None,
    }
}

/// Retain unconfirmed metadata and stale summary windows from the last compatible quota.
/// Fresh model-level data remains fresh.
pub(crate) fn preserve_failed_quota_summary(quota: &mut QuotaData, previous: Option<&QuotaData>) {
    if quota.is_forbidden {
        return;
    }
    let Some(previous) = previous else {
        return;
    };
    if previous.is_forbidden
        || (quota.project_id.is_some() && previous.project_id != quota.project_id)
        || (quota.subscription_tier.is_some()
            && previous.subscription_tier != quota.subscription_tier)
        || (quota.is_gcp_tos.is_some()
            && previous.is_gcp_tos.is_some()
            && previous.is_gcp_tos != quota.is_gcp_tos)
    {
        return;
    }
    if quota.project_id.is_none() {
        quota.project_id.clone_from(&previous.project_id);
    }
    if quota.subscription_tier.is_none() {
        quota
            .subscription_tier
            .clone_from(&previous.subscription_tier);
    }
    if quota.is_gcp_tos.is_none() {
        quota.is_gcp_tos = previous.is_gcp_tos;
    }
    if !quota.quota_summary_stale {
        return;
    }
    let previous_groups = previous
        .quota_summary_groups
        .clone()
        .map(crate::models::quota::QuotaSummaryGroup::without_retired_argon)
        .filter(|groups| !groups.is_empty());
    let summary_window_ids: std::collections::HashSet<String> = previous_groups
        .iter()
        .flatten()
        .flat_map(|group| group.windows.iter().map(|window| window.id.clone()))
        .collect();
    let is_summary_window = |name: &str| {
        !crate::models::quota::QuotaSummaryWindow::is_retired_argon(name)
            && (summary_bucket_family(name).is_some() || summary_window_ids.contains(name))
    };

    for model in previous
        .models
        .iter()
        .filter(|model| is_summary_window(&model.name))
    {
        if !quota
            .models
            .iter()
            .any(|current| current.name == model.name)
        {
            quota.models.push(model.clone());
        }
    }
    if quota.quota_summary_groups.is_none() {
        quota.quota_summary_groups = previous_groups;
    }
    if quota
        .quota_summary_groups
        .as_ref()
        .is_some_and(|groups| !groups.is_empty())
        || quota
            .models
            .iter()
            .any(|model| is_summary_window(&model.name))
    {
        quota.quota_summary_updated_at = previous
            .quota_summary_updated_at
            .or_else(|| (!previous.quota_summary_stale).then_some(previous.last_updated));
    }
}
