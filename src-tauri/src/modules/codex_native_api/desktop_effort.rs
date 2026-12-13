use axum::http::HeaderMap;
use serde_json::{json, Value};

pub(crate) const WORKBUDDY_FLASH_MODEL: &str = "workbuddy/deepseek-v4.1-flash";
pub(crate) const WORKBUDDY_EFFORT_HEADER: &str = "x-cockpit-workbuddy-effort-order";

// Codex desktop shows its first three effort labels while WorkBuddy keeps the
// provider's original three strengths. Other clients continue to send raw values.
const WORKBUDDY_FLASH_EFFORTS: [(&str, &str); 3] =
    [("low", "low"), ("medium", "high"), ("high", "max")];

pub(crate) fn workbuddy_flash_display_effort(upstream: &str) -> Option<&'static str> {
    WORKBUDDY_FLASH_EFFORTS
        .iter()
        .find(|(_, value)| *value == upstream)
        .map(|(display, _)| *display)
}

pub(super) fn map_workbuddy_desktop_effort(headers: &HeaderMap, body: &mut Value) {
    if headers
        .get(WORKBUDDY_EFFORT_HEADER)
        .is_none_or(|value| value != "1")
        || body["model"] != WORKBUDDY_FLASH_MODEL
    {
        return;
    }
    if let Some(effort) = body.pointer_mut("/reasoning/effort") {
        if let Some((_, upstream)) = WORKBUDDY_FLASH_EFFORTS
            .iter()
            .find(|(display, _)| effort.as_str() == Some(*display))
        {
            *effort = json!(upstream);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn workbuddy_desktop_effort_uses_upstream_strength_only_for_the_opted_in_model() {
        let mut desktop = HeaderMap::new();
        desktop.insert(WORKBUDDY_EFFORT_HEADER, HeaderValue::from_static("1"));
        for (display, upstream) in WORKBUDDY_FLASH_EFFORTS {
            let mut request =
                json!({"model": WORKBUDDY_FLASH_MODEL, "reasoning":{"effort":display}});
            map_workbuddy_desktop_effort(&HeaderMap::new(), &mut request);
            assert_eq!(request["reasoning"]["effort"], display);
            map_workbuddy_desktop_effort(&desktop, &mut request);
            assert_eq!(request["reasoning"]["effort"], upstream);
            assert_eq!(workbuddy_flash_display_effort(upstream), Some(display));
        }
        let mut unrelated = json!({"model":"workbuddy/hy4std","reasoning":{"effort":"high"}});
        map_workbuddy_desktop_effort(&desktop, &mut unrelated);
        assert_eq!(unrelated["reasoning"]["effort"], "high");
    }
}
