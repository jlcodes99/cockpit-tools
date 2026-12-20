// agy invokes this command repeatedly, including before authentication completes.
// Never persist its status payload (it also contains account and session data).
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

fn plan<'a>(status: &'a serde_json::Value, expected: &str) -> Option<&'a str> {
    let email = status.get("email")?.as_str()?.trim().to_ascii_lowercase();
    let tier = status.get("plan_tier")?.as_str()?.trim();
    if email.is_empty() || tier.is_empty() || format!("{:x}", Sha256::digest(email)) != expected {
        return None;
    }
    Some(tier)
}

pub fn run() -> Option<()> {
    let expected = std::env::var("COCKPIT_PLAN_ID").ok()?;
    let home = std::path::PathBuf::from(std::env::var_os("HOME")?);
    let status = serde_json::from_reader(std::io::stdin().lock().take(512 * 1024)).ok()?;
    let tier = plan(&status, &expected)?;
    let mut file = std::fs::File::create_new(home.join("cockpit-plan.json")).ok()?;
    file.write_all(serde_json::to_string(tier).ok()?.as_bytes())
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn antigravity_status_requires_matching_account_and_nonempty_plan() {
        let expected = format!("{:x}", Sha256::digest("a@example.org"));
        let mut status = serde_json::json!({"email":"A@example.org","plan_tier":"  "});
        assert_eq!(plan(&status, &expected), None);
        status["plan_tier"] = "Google AI Pro".into();
        assert_eq!(plan(&status, &expected), Some("Google AI Pro"));
        status["email"] = "b@example.org".into();
        assert_eq!(plan(&status, &expected), None);
    }
}
