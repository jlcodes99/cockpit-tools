//! Compile selected current quota functions against synthetic account/HTTP boundaries.
use std::{env, fs, path::PathBuf};

fn function(source: &str, name: &str) -> String {
    let needle = format!("fn {name}(");
    assert_eq!(
        source.match_indices(&needle).count(),
        1,
        "production helper name must be unique: {name}"
    );
    let at = source
        .find(&needle)
        .unwrap_or_else(|| panic!("missing production helper {name}"));
    let start = source[..at].rfind('\n').map_or(0, |n| n + 1);
    let open = at + source[at..].find('{').expect("function body");
    let mut depth = 0;
    for (offset, ch) in source[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return source[start..=open + offset].to_string();
        }
    }
    panic!("unterminated production helper {name}");
}
fn main() {
    let quota = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("../../src-tauri/src/modules/codex_quota.rs");
    println!("cargo:rerun-if-changed={}", quota.display());
    let source = fs::read_to_string(&quota).expect("read production quota source");
    let helpers = [
        "parse_reset_credit_timestamp_value",
        "parse_subscription_timestamp",
    ]
    .map(|name| function(&source, name))
    .join("\n\n");
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("quota_pure_helpers.rs"),
        helpers,
    )
    .expect("write generated pure helper module");
    let transport = [
        "fetch_account_reset_credits_for_identity",
        "check_reset_identity",
        "fetch_account_reset_credits_checked",
        "parse_reset_credit_consume_response",
        "post_reset_credit_once",
        "extract_detail_code_from_body",
        "is_unauthorized_error",
        "consume_reset_credit_with_request_id",
    ]
    .map(|name| function(&source, name))
    .join("\n\n");
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("quota_transport_helpers.rs"),
        transport,
    )
    .expect("write generated transport helper module");
}
