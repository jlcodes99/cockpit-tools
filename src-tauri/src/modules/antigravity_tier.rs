//! Display rules for the native menu and embedded desktop scripts.
//! The React account overview imports these same two resources directly.
use serde::Deserialize;
use std::sync::LazyLock;

const RULES_JSON: &str = include_str!("../../../src/utils/antigravityTier.json");

pub(super) fn injected_resolver() -> &'static str {
    static SCRIPT: LazyLock<String> = LazyLock::new(|| {
        let (_, resolver) = include_str!("../../../src/utils/antigravityTier.mjs")
            .split_once("export default ")
            .expect("Antigravity tier resolver must be a default expression");
        format!("(() => {{ const rules = {RULES_JSON}; return {resolver} }})();")
    });
    &SCRIPT
}

#[derive(Deserialize)]
struct Rules {
    prefixes: Vec<String>,
    suffix: String,
    badges: Vec<Badge>,
}

#[derive(Deserialize)]
struct Badge {
    label: String,
    aliases: Vec<String>,
    #[serde(default)]
    tokens: Vec<String>,
}

static RULES: LazyLock<Rules> = LazyLock::new(|| {
    serde_json::from_str(RULES_JSON).expect("invalid Antigravity subscription definitions")
});

pub(super) fn display_label(raw: Option<&str>) -> Option<String> {
    let raw = raw?.trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("unknown") {
        return None;
    }
    let slug = raw
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let name = RULES
        .prefixes
        .iter()
        .find_map(|p| slug.strip_prefix(p))
        .unwrap_or(&slug);
    let stripped = name.strip_suffix(&RULES.suffix).unwrap_or(name);
    let exact = |key: &str| {
        RULES
            .badges
            .iter()
            .find(|b| b.aliases.iter().any(|id| id == key))
    };
    let badge = exact(&slug).or_else(|| exact(stripped)).or_else(|| {
        let bounded = format!("-{slug}-");
        RULES.badges.iter().find(|b| {
            b.tokens
                .iter()
                .any(|token| bounded.contains(&format!("-{token}-")))
        })
    });
    Some(badge.map_or(raw, |b| b.label.as_str()).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn antigravity_tier_labels_follow_the_shared_table_before_generic_tokens() {
        for badge in &RULES.badges {
            for id in &badge.aliases {
                assert_eq!(display_label(Some(id)).as_ref(), Some(&badge.label), "{id}");
            }
        }
        for (value, expected) in [
            ("Gemini Teams Standard", "TEAM"),
            ("Gemini Team Standard", "TEAM"),
            ("Gemini Enterprise Standard", "ENTERPRISE"),
            ("standard-tier", "FREE"),
            ("G1-ULTRA-LITE-TIER", "ULTRA 5X"),
            ("G1_ULTRA_TIER", "ULTRA 20X"),
            ("Google AI Ultra 5x", "ULTRA 5X"),
            ("Google AI Ultra 20x", "ULTRA 20X"),
            ("Google One AI Premium", "PREMIUM"),
            ("GCP-GE-ULTRA-TIER", "ULTRA"),
            ("  New-Plan  ", "New-Plan"),
        ] {
            assert_eq!(display_label(Some(value)).as_deref(), Some(expected));
        }
        for unknown in [None, Some(""), Some(" UNKNOWN ")] {
            assert_eq!(display_label(unknown), None);
        }
    }
}
