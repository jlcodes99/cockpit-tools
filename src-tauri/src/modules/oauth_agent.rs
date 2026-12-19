// Only use a cached desktop version on the request path. A cold start keeps
// the previous compatibility UA until the background probe completes.
pub(super) fn user_agent() -> String {
    static PROBE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    static STARTED: std::sync::Once = std::sync::Once::new();
    let cached = super::cached_desktop_version();
    if cached.is_none() {
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            STARTED.call_once(|| {
                runtime.spawn_blocking(|| {
                    let _ = PROBE.set(super::detect_desktop_version());
                });
            });
        }
    }
    format_agent(cached.as_deref().or_else(|| PROBE.get()?.as_deref()))
}

fn format_agent(version: Option<&str>) -> String {
    let version = version.unwrap_or("").trim();
    let version = version
        .strip_suffix(".0")
        .filter(|v| v.matches('.').count() == 2)
        .unwrap_or(version);
    let valid = version.matches('.').count() == 2
        && version
            .split('.')
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    format!(
        "vscode/1.X.X (Antigravity/{})",
        if valid { version } else { "4.3.0" }
    )
}

#[test]
fn desktop_version_only_for_token_request_agent() {
    for (input, expected) in [
        (Some("2.41.3"), "2.41.3"),
        (Some("2.42.0.0"), "2.42.0"),
        (Some("2.42.0"), "2.42.0"),
        (Some("2.42.0\r\nX: bad"), "4.3.0"),
        (None, "4.3.0"),
    ] {
        assert_eq!(
            format_agent(input),
            format!("vscode/1.X.X (Antigravity/{expected})")
        );
    }
}
