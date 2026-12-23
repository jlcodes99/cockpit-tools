//! Read the user-facing agy failure, never the login prompt or the whole stderr log.
use regex::Regex;
use std::sync::LazyLock;
use url::Url;

static ANSI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[0-9;?]*[a-zA-Z]").unwrap());
static CREDENTIAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?ix)
        ya29\.[\w.-]+
        | \b(?:1//|4/|4%2f|1%2f%2f)[\w.%/-]+
        | eyJ[\w-]+\.[\w-]+\.[\w-]+
        | (?:bearer|basic)\s+[\w./+=-]+
        | (?:access_token|refresh_token|id_token|client_secret|password|code_verifier|authorization_code)["']?\s*[:=]\s*["']?[^"'\s,&]+
        | \b(?:code|state)=[^"'\s,&]+
    "#).unwrap()
});
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[a-zA-Z][a-zA-Z0-9+.-]*://[^\s"']+"#).unwrap());
static ACTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^([^:\n]+):\s*(https://\S+)$").unwrap());
static PLAN_VERIFICATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:verification (?:is )?required|verify your account|validation_required)")
        .unwrap()
});

#[derive(Debug, Default)]
pub(super) struct CliError {
    pub message: String,
    pub validation_url: Option<String>,
    pub appeal_url: Option<String>,
}

fn action_url(raw: &str, secrets: &[&str]) -> bool {
    let Ok(url) = Url::parse(raw) else {
        return false;
    };
    url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && !raw.contains('\\')
        && !CREDENTIAL.is_match(url.path())
        && !url.fragment().is_some_and(|part| CREDENTIAL.is_match(part))
        && !secrets.iter().any(|v| !v.is_empty() && raw.contains(v))
        && !url.query_pairs().any(|(key, value)| {
            matches!(
                key.to_ascii_lowercase().as_str(),
                "code"
                    | "access_token"
                    | "refresh_token"
                    | "id_token"
                    | "client_secret"
                    | "code_verifier"
                    | "code_challenge"
            ) || CREDENTIAL.is_match(&value)
        })
        && !url.path().contains("/oauth2/")
        && !url.path().contains("/oauth-callback")
}

impl CliError {
    pub fn parse(text: &str, secrets: &[&str]) -> Self {
        let mut result = Self::default();
        let mut body = Vec::new();
        let text = ANSI.replace_all(text, "");
        let tos = text
            .to_ascii_lowercase()
            .contains("terms of service violation")
            || super::quota::is_tos_denial(&text);
        for line in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(parts) = ACTION.captures(line) {
                let label = parts[1].trim().to_ascii_lowercase();
                let url = &parts[2];
                if action_url(url, secrets) {
                    if matches!(
                        label.as_str(),
                        "verify"
                            | "verify account"
                            | "verify your account"
                            | "verification"
                            | "validation url"
                    ) {
                        result.validation_url = Some(url.to_string());
                    } else if label.contains("appeal") || (tos && !body.is_empty()) {
                        result.appeal_url = Some(url.to_string());
                    }
                }
                continue;
            }
            // agy selectUnifiedPlan appends the action URL in parentheses.
            // Separate it before redacting the text, just like "Verify account:".
            let mut message = line;
            if let Some((reason, url)) = line.strip_suffix(')').and_then(|s| s.rsplit_once(" (")) {
                if PLAN_VERIFICATION.is_match(reason)
                    && url.starts_with("https://")
                    && !url.contains(char::is_whitespace)
                    && action_url(url, secrets)
                {
                    result.validation_url.get_or_insert_with(|| url.to_string());
                    message = reason;
                }
            }
            let mut safe = message.to_string();
            for secret in secrets.iter().filter(|s| !s.is_empty()) {
                safe = safe.replace(*secret, "[REDACTED]");
            }
            let safe = ADDRESS.replace_all(&safe, "[REDACTED]");
            body.push(CREDENTIAL.replace_all(&safe, "[REDACTED]").into_owned());
        }
        result.message = body
            .join("\n")
            .chars()
            .filter(|c| *c == '\n' || !c.is_control())
            .take(1200)
            .collect();
        result
    }

    // agy prints a final Error: line followed by an optional action on a separate line.
    // Do not include adjacent debug lines, echoed stdin or the browser authorization URL.
    pub fn from_output(stdout: &[u8], stderr: &[u8], secrets: &[&str]) -> Option<Self> {
        for stream in [stderr, stdout] {
            let raw = String::from_utf8_lossy(stream);
            let text = ANSI.replace_all(&raw, "");
            let lines = text.lines().rev().map(str::trim);
            let mut links = Vec::new();
            for line in lines {
                if line.starts_with("Error:") || line.starts_with("AGY_ERROR:") {
                    links.push(line);
                    links.reverse();
                    let detail = Self::parse(&links.join("\n"), secrets);
                    return (!detail.message.is_empty()
                        || detail.validation_url.is_some()
                        || detail.appeal_url.is_some())
                    .then_some(detail);
                }
                if ACTION.is_match(line) {
                    links.push(line);
                } else if !line.is_empty() {
                    links.clear();
                }
            }
        }
        let payload = serde_json::from_slice::<serde_json::Value>(stdout).ok()?;
        let error = payload.get("error")?.as_str()?.trim();
        (!error.is_empty()).then(|| Self::parse(error, secrets))
    }

    // Login and switch commands use string errors. Keep the CLI action lines separate
    // from the message, so the UI can offer the original link without copying it as text.
    pub fn display(mut self) -> String {
        if let Some(url) = self.validation_url {
            self.message.push_str(&format!("\nVerify account: {url}"));
        }
        if let Some(url) = self.appeal_url {
            self.message.push_str(&format!("\nAppeal: {url}"));
        }
        self.message
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_error_and_its_action_survive_login() {
        let err = CliError::from_output(b"https://accounts.google.com/o/oauth2/auth?state=private",
            b"E1220 22:57:48 unified_oauth.go:278] token exchange failed\n\x1b[31mError: Verification required.\x1b[0m\r\nVerify account: https://accounts.google.com/signin/v4/check?state=one&continue=a%2Fb\r\nprivate\n", &[]).unwrap();
        assert_eq!(err.message, "Error: Verification required.");
        assert_eq!(
            err.validation_url.as_deref(),
            Some("https://accounts.google.com/signin/v4/check?state=one&continue=a%2Fb")
        );
        assert!(err.appeal_url.is_none());
        assert_eq!(err.display(), "Error: Verification required.\nVerify account: https://accounts.google.com/signin/v4/check?state=one&continue=a%2Fb");
    }

    #[test]
    fn keeps_original_oauth_reason_but_not_input_tokens_or_proxy() {
        let err = CliError::from_output(b"", br#"Error: token exchange failed: oauth2: "invalid_grant" "Bad Request" 4/private echo ya29.private http://user:pass@localhost:8000 Bearer private"#, &["echo"]).unwrap();
        assert!(err.message.contains(r#""invalid_grant" "Bad Request""#));
        for value in ["private", "echo", "pass"] {
            assert!(!err.message.contains(value));
        }
    }

    #[test]
    fn accepts_official_appeal_labels_but_not_unrelated_or_sensitive_links() {
        let value = CliError::from_output(
            br#"{"error":"Blocked.\nSubmit Appeal: https://support.google.com/form?id=42"}"#,
            b"",
            &[],
        )
        .unwrap();
        assert_eq!(
            value.appeal_url.as_deref(),
            Some("https://support.google.com/form?id=42")
        );
        for line in [
            "Appeal: javascript:alert(1)",
            "Help: https://example.com",
            "Verify account: https://user:password@host/",
            "Appeal: https://example.com/?code=private",
            "Verify account: https://accounts.google.com/check?value=ya29.private",
        ] {
            let err = CliError::parse(line, &[]);
            assert!(err.appeal_url.is_none() && err.validation_url.is_none());
        }
    }

    #[test]
    fn plan_verification_keeps_the_action_out_of_copied_error_text() {
        let reason = "Error: Account verification is required for your personal Antigravity plan. Verify your account to continue.";
        let url = "https://accounts.google.com/signin/v4/check?state=one&continue=a%2Fb";
        for text in [
            format!("{reason} ({url})"),
            format!("{reason}\nVerify: {url}"),
        ] {
            let err = CliError::from_output(b"", text.as_bytes(), &[]).unwrap();
            assert_eq!(err.message, reason);
            assert_eq!(err.display(), format!("{reason}\nVerify account: {url}"));
        }
        assert!(
            CliError::parse(&format!("Error: Network error ({url})"), &[])
                .validation_url
                .is_none()
        );
        for unsafe_url in [
            "https://example.org/oauth-callback?state=private",
            "https://accounts.google.com/o/oauth2/auth?state=private",
            "https://example.org/check?code=private",
            "https://example.org/check?token=ya29.private",
            "https://example.org/4/private",
            "https://example.org/check?flow=submitted",
            "http://example.org/private",
        ] {
            let err = CliError::parse(&format!("{reason} ({unsafe_url})"), &["submitted"]);
            assert!(err.validation_url.is_none());
            assert!(!err.message.contains("private"));
        }
    }
}
