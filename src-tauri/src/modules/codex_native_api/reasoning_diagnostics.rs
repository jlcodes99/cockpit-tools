//! Content-free observations only. These values must never drive forwarding or
//! the caller's reasoning ceiling. In particular, "disabled" is not "none".
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordedEffort {
    None,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
    Ultra,
    Auto,
    Persistent,
    Disabled,
    Enabled,
    Adaptive,
    Unspecified,
    Unknown,
}

impl RecordedEffort {
    pub(crate) fn parse(value: &str) -> Self {
        // An arbitrary request field can contain credentials or very long text.
        // Only the finite vocabulary below crosses the diagnostic boundary.
        let value = value.trim();
        if value.len() > 16 {
            return Self::Unknown;
        }
        match value.to_ascii_lowercase().as_str() {
            "none" => Self::None,
            "minimal" | "min" => Self::Minimal,
            "low" => Self::Low,
            "medium" | "med" | "default" => Self::Medium,
            "high" => Self::High,
            "xhigh" | "x-high" | "extra_high" | "extrahigh" => Self::Xhigh,
            "max" => Self::Max,
            "ultra" => Self::Ultra,
            "auto" => Self::Auto,
            "persistent" => Self::Persistent,
            "disabled" => Self::Disabled,
            _ => Self::Unknown,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
            Self::Ultra => "ultra",
            Self::Auto => "auto",
            Self::Persistent => "persistent",
            Self::Disabled => "disabled",
            Self::Enabled => "enabled",
            Self::Adaptive => "adaptive",
            Self::Unspecified => "unspecified",
            Self::Unknown => "unknown",
        }
    }

    fn from_value(value: &Value) -> Self {
        value.as_str().map(Self::parse).unwrap_or(Self::Unknown)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningSource {
    Persistent,
    Effort,
    ChatEffort,
    OutputEffort,
    Thinking,
}

/// A missing snapshot means no observation. An observed but absent field is
/// explicit. A configuration update never hides a top-level Persistent request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReasoningSnapshot {
    pub mode: RecordedEffort,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ReasoningSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration_effort: Option<RecordedEffort>,
}

pub(super) fn persistent_deadline(setting: &Value) -> bool {
    setting["deadline"] == "24h"
}

impl ReasoningSnapshot {
    pub(super) fn capture(body: &Value) -> Self {
        let configuration_effort = body["input"].as_array().and_then(|items| {
            items.iter().rev().find_map(|item| {
                if item["type"] != "configuration_update" {
                    return None;
                }
                item["reasoning"]
                    .get("effort")
                    .map(RecordedEffort::from_value)
            })
        });
        let (mode, source) =
            if let Some(setting) = body["reasoning"]["experimental"].get("persistent") {
                let mode = if persistent_deadline(setting) {
                    RecordedEffort::Persistent
                } else {
                    RecordedEffort::Unknown
                };
                (mode, Some(ReasoningSource::Persistent))
            } else if let Some(value) = body["reasoning"].get("effort") {
                (
                    RecordedEffort::from_value(value),
                    Some(ReasoningSource::Effort),
                )
            } else if let Some(value) = body.get("reasoning_effort") {
                (
                    RecordedEffort::from_value(value),
                    Some(ReasoningSource::ChatEffort),
                )
            } else if let Some(value) = body["output_config"].get("effort") {
                (
                    RecordedEffort::from_value(value),
                    Some(ReasoningSource::OutputEffort),
                )
            } else if let Some(value) = body["thinking"].get("type") {
                // These are wire modes for Messages, not Codex effort levels.
                let mode = match value.as_str() {
                    Some("enabled") => RecordedEffort::Enabled,
                    Some("adaptive") => RecordedEffort::Adaptive,
                    Some("disabled") => RecordedEffort::Disabled,
                    _ => RecordedEffort::Unknown,
                };
                (mode, Some(ReasoningSource::Thinking))
            } else {
                (RecordedEffort::Unspecified, None)
            };
        Self {
            mode,
            source,
            configuration_effort,
        }
    }

    pub(crate) fn summary(self) -> &'static str {
        if self.source == Some(ReasoningSource::Persistent) {
            self.mode.label()
        } else {
            self.configuration_effort.unwrap_or(self.mode).label()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn distinguishes_persistent_disabled_unknown_and_omission_without_copying_values() {
        for (body, expected) in [
            (
                json!({"reasoning":{"experimental":{"persistent":{"deadline":"24h"}}}}),
                "persistent",
            ),
            (json!({"reasoning":{"effort":"disabled"}}), "disabled"),
            (json!({"reasoning":{"effort":"none"}}), "none"),
            (json!({"reasoning":{"effort":"max"}}), "max"),
            (json!({"reasoning":{"effort":"private-value"}}), "unknown"),
            (json!({"reasoning":{"effort":false}}), "unknown"),
            (
                json!({"reasoning":{"experimental":{"persistent":{"deadline":"private-value"}}}}),
                "unknown",
            ),
            (json!({"reasoning":{"summary":"auto"}}), "unspecified"),
            (json!({}), "unspecified"),
        ] {
            let before = body.clone();
            let snapshot = ReasoningSnapshot::capture(&body);
            assert_eq!(snapshot.summary(), expected);
            assert!(!serde_json::to_string(&snapshot)
                .unwrap()
                .contains("private-value"));
            assert_eq!(body, before);
        }
    }

    #[test]
    fn records_protocol_fields_and_configuration_collapse_independently() {
        let mut request = json!({
            "reasoning":{"effort":"low"},
            "input":[{"type":"configuration_update","reasoning":{"effort":"disabled"}}]
        });
        let client = ReasoningSnapshot::capture(&request);
        super::super::chatgpt_plan_request::collapse_configuration_updates(&mut request, false)
            .unwrap();
        let sent = ReasoningSnapshot::capture(&request);
        assert_eq!(client.mode, RecordedEffort::Low);
        assert_eq!(client.configuration_effort, Some(RecordedEffort::Disabled));
        assert_eq!(sent.mode, RecordedEffort::Disabled);
        assert_eq!(sent.configuration_effort, None);
        for (wire, field, value) in [
            (
                json!({"reasoning_effort":"high"}),
                ReasoningSource::ChatEffort,
                "high",
            ),
            (
                json!({"thinking":{"type":"enabled"}}),
                ReasoningSource::Thinking,
                "enabled",
            ),
            (
                json!({"thinking":{"type":"adaptive"}}),
                ReasoningSource::Thinking,
                "adaptive",
            ),
            (
                json!({"thinking":{"type":"disabled"}}),
                ReasoningSource::Thinking,
                "disabled",
            ),
            (
                json!({"thinking":{"type":"adaptive"},"output_config":{"effort":"low"}}),
                ReasoningSource::OutputEffort,
                "low",
            ),
        ] {
            let observed = ReasoningSnapshot::capture(&wire);
            assert_eq!(observed.source, Some(field));
            assert_eq!(observed.summary(), value);
        }
    }

    #[test]
    fn keeps_both_the_last_configuration_and_explicit_client_mode() {
        let mut body = json!({"reasoning":{"experimental":{"persistent":{"deadline":"24h"}}},
            "input":[{"type":"configuration_update","reasoning":{"effort":"low"}},
                     {"type":"configuration_update","reasoning":{"effort":"disabled"}},
                     {"type":"message","content":"unlogged"}]});
        let snapshot = ReasoningSnapshot::capture(&body);
        assert_eq!(snapshot.summary(), "persistent");
        assert_eq!(
            snapshot.configuration_effort,
            Some(RecordedEffort::Disabled)
        );
        body.as_object_mut().unwrap().remove("reasoning");
        let update = ReasoningSnapshot::capture(&body);
        assert_eq!(update.summary(), "disabled");
        assert!(update.source.is_none());
    }
}
